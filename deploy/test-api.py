#!/usr/bin/env python3
"""Exercise the native public API against a disposable PostgreSQL database, no slicer or S3.

DATABASE_URL must name a *fresh, disposable* database. Start this script from any directory.
The server, local object store, printer catalog and generated project are private to the run.
"""
import argparse
import contextlib
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import uuid
import zipfile

from smoke import Client

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / 'tests/fixtures'


def expect_error(status, operation):
    try:
        operation()
    except RuntimeError as err:
        if isinstance(err.__cause__, urllib.error.HTTPError) and err.__cause__.code == status:
            return
        raise
    raise AssertionError(f'expected HTTP {status}')


def make_project(root):
    path = root / ('деталь_' * 14 + 'fixture.3mf')
    with zipfile.ZipFile(FIXTURES / 'native-p1s.3mf') as src, zipfile.ZipFile(path, 'w') as dst:
        for entry in src.infolist():
            value = src.read(entry)
            if entry.filename == 'Metadata/project_settings.config':
                settings = json.loads(value)
                settings['printer_model'] = 'Test Corner Bed'
                settings['enable_support'] = '0'
                value = json.dumps(settings).encode()
            dst.writestr(entry, value)
    return path


@contextlib.contextmanager
def server(binary, root):
    db = os.environ['DATABASE_URL']
    if not urllib.parse.urlsplit(db).path.startswith('/goat_contract_'):
        raise ValueError('use a disposable database named goat_contract_*')
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    origin = f'http://127.0.0.1:{port}'
    log = root / 'server.log'
    env = dict(os.environ, GOAT_MODE='server', GOAT_ROLE='all', PRODUCTION_MODE='false',
               GOAT_BIND=f'127.0.0.1:{port}', GOAT_JOBS_ROOT=str(root / 'jobs'),
               GOAT_PROFILES_DIR=str(FIXTURES / 'profiles'), LOCAL_STORAGE_ROOT=str(root / 'files'),
               STORAGE_MODE='file', COOKIE_SECURE='false',
               WORKER_CPUS='2', MAX_QUEUE='10', MAX_UPLOAD_BYTES=str(50 << 20), UPLOAD_MEMORY_MIB='256', ADMIN_LOGIN='admin', ADMIN_PASSWORD=uuid.uuid4().hex)
    with log.open('wb') as out, subprocess.Popen([binary], env=env, stdout=out, stderr=out) as proc:
        try:
            for _ in range(120):
                if proc.poll() is not None:
                    raise RuntimeError('server exited')
                try:
                    with urllib.request.urlopen(origin+'/api/v2/health', timeout=2) as res:
                        if json.load(res)['liveWorkers']:
                            break
                except OSError:
                    pass
                time.sleep(0.5)
            else:
                raise TimeoutError('no live worker')
            yield origin, env['ADMIN_PASSWORD']
        except BaseException:
            print(log.read_text(errors='replace')[-6000:])
            raise
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()


def upload_queue(origin, owner, reader, project):
    clients = [owner, reader]
    for _ in range(8):
        client = Client(origin)
        client.call('POST', '/auth/register', {'login':'native-'+uuid.uuid4().hex[:12], 'password':uuid.uuid4().hex})
        clients.append(client)

    def reserve(client, size):
        return client.call('POST', '/uploads', {'name':project.name, 'sizeBytes':size})

    # Ten small files fit at once; a pair of maximum-size files uses most of the same budget.
    data = project.read_bytes()
    with ThreadPoolExecutor(max_workers=10) as pool:
        small = list(pool.map(lambda c: reserve(c, len(data)), clients))
        assert all(t['state']=='UPLOADING' for t in small)
        def send(pair):
            client, ticket = pair
            route = '/uploads/'+ticket['fileId']
            ready = client.call('PUT', route+'/content', data)
            assert ready['state']=='READY'
            return client.job({'kind':'PACK', 'fileId':ready['fileId'], 'profileId':ready['profileId']})['jobId']
        jobs = list(pool.map(send, zip(clients, small)))
        positions = [c.call('GET', '/jobs/'+j)['queuePosition'] for c,j in zip(clients, jobs)]
        assert sorted(positions) == list(range(1, 11))

        # Workers are paused. A full compute queue must stall new uploads without losing their place.
        overflow = reserve(owner, len(data))
        pending = '/uploads/'+overflow['fileId']
        assert overflow['state']=='WAITING'
        assert owner.call('POST', pending+'/claim')['queuePosition']==1
        i = positions.index(1)
        clients[i].call('POST', '/jobs/'+jobs[i]+'/cancel')
        assert owner.call('POST', pending+'/claim')['state']=='UPLOADING'
        owner.call('DELETE', pending)
        for client, job, ticket, pos in zip(clients, jobs, small, positions):
            route = '/jobs/'+job
            if pos != 1:
                client.call('POST', route+'/cancel')
            assert client.call('GET', route)['status']=='CANCELLED'
            client.call('DELETE', route)
            client.call('DELETE', '/uploads/'+ticket['fileId'])

        heavy = list(pool.map(lambda c: reserve(c, 50 << 20), clients))
    active = [(c, t) for c, t in zip(clients, heavy) if t['state']=='UPLOADING']
    waiting = sorted([(c, t) for c, t in zip(clients, heavy) if t['state']=='WAITING'],
                     key=lambda pair: pair[1]['queuePosition'])
    assert len(active)==2 and [t['queuePosition'] for _,t in waiting]==list(range(1,9))
    first, first_ticket = waiting[0]
    route = '/uploads/'+first_ticket['fileId']
    outsider = active[0][0]
    expect_error(404, lambda: outsider.call('POST', route+'/claim'))
    expect_error(404, lambda: outsider.call('DELETE', route))
    expect_error(400, lambda: first.call('PUT', route+'/content', data))
    assert first.call('POST', route+'/claim')['queuePosition']==1
    assert first.call('GET', '/uploads')[0]['queuePosition']==1
    expect_error(404, lambda: outsider.call('POST', route+'/cancel'))
    first.call('POST', route+'/cancel')
    expect_error(404, lambda: first.call('POST', route+'/claim'))
    next_client, next_ticket = waiting[1]
    claim = '/uploads/'+next_ticket['fileId']+'/claim'
    assert next_client.call('POST', claim)['queuePosition']==1
    outsider.call('DELETE', '/uploads/'+active[0][1]['fileId'])
    last, last_ticket = waiting[-1]
    assert last.call('POST', '/uploads/'+last_ticket['fileId']+'/claim')['state']=='WAITING'
    for _ in range(2):
        assert next_client.call('POST', claim)['state']=='UPLOADING'
    for client,ticket in active[1:] + waiting[1:]:
        client.call('DELETE', '/uploads/'+ticket['fileId'])

    # Same account: a second upload waits instead of being rejected.
    one = reserve(owner, len(data))
    two = reserve(owner, len(data))
    assert two['state']=='WAITING'
    second = '/uploads/'+two['fileId']
    expect_error(400, lambda: owner.call('PUT', second+'/content', data))
    owner.call('DELETE', '/uploads/'+one['fileId'])
    assert owner.call('POST', second+'/claim')['state']=='UPLOADING'
    assert owner.call('PUT', second+'/content', data)['state']=='READY'
    expect_error(404, lambda: owner.call('POST', second+'/cancel'))
    assert owner.call('GET', second)['state']=='READY'
    owner.call('DELETE', second)
    print('PASS: 10 concurrent uploads, weighted admission, FIFO, cancellation and ownership')


def check(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        project = make_project(root)
        with server(binary, root) as (origin, password):
            admin, owner, reader = (Client(origin) for _ in range(3))
            admin.call('POST', '/auth/login', {'login':'admin', 'password':password})
            def pause(value):
                admin.call('POST', '/admin/system', {'maxParallel':1, 'paused':value, 'reason':'contract test'})
            pause(True)
            assert owner.call('GET', '/auth/session') is None
            for path in ['/auth/me', '/jobs', '/uploads', '/profiles', '/compute', '/profiles/test_corner_bed/packer-profile']:
                expect_error(401, lambda: owner.call('GET', path))
            expect_error(401, lambda: owner.call('POST', '/uploads', {'name':'fixture.3mf','sizeBytes':100}))
            expect_error(401, lambda: owner.job({'kind':'PACK'}))
            expect_error(404, lambda: owner.call('POST', '/auth/guest'))
            for client in (owner, reader):
                creds = {'login':'native-'+uuid.uuid4().hex[:12], 'password':uuid.uuid4().hex}
                account = client.call('POST', '/auth/register', creds)
                assert client.call('GET', '/auth/session')['id'] == account['id']
                client.call('POST', '/auth/logout')
                expect_error(401, lambda: client.call('GET', '/jobs'))
                assert client.call('POST', '/auth/login', creds)['id'] == account['id']
            expect_error(403, lambda: owner.call('POST', '/uploads', {}, {'X-XSRF-TOKEN':'invalid'}))
            upload_queue(origin, owner, reader, project)
            upload = owner.upload(project)
            assert upload['profileId'] == 'test_corner_bed' and upload['originalName'] == project.name
            body = {'kind':'PACK', 'fileId':upload['fileId'], 'profileId':upload['profileId'], 'attempts':50, 'precision':'fast', 'layout':'grid'}
            key = {'Idempotency-Key':uuid.uuid4().hex}
            job = owner.call('POST', '/jobs', body, key)['jobId']
            assert owner.call('POST', '/jobs', body, key)['jobId'] == job
            expect_error(409, lambda: owner.call('POST', '/jobs', dict(body, attempts=60), key))
            route = '/jobs/'+job
            expect_error(404, lambda: reader.call('GET', route))
            expect_error(404, lambda: reader.call('POST', route+'/input/download'))
            token = owner.call('POST', route+'/share')['readToken']
            visitor = Client(origin)
            expect_error(401, lambda: visitor.call('POST', '/access', {'jobId':job, 'token':token}))
            expect_error(401, lambda: visitor.call('GET', route+'/input/file'))
            reader.call('POST', '/access', {'jobId':job, 'token':token})
            assert reader.call('GET', route)['canManage'] is False
            expect_error(404, lambda: reader.call('DELETE', route))
            owner.call('POST', route+'/share')
            expect_error(404, lambda: reader.call('GET', route))
            expect_error(404, lambda: reader.call('POST', route+'/cancel'))
            assert owner.call('GET', route)['queuePosition'] == 1
            owner.call('POST', route+'/cancel')
            owner.call('POST', route+'/cancel')
            assert owner.call('GET', route)['status'] == 'CANCELLED'
            owner.call('DELETE', route)
            pause(False)
            for warm in (False, True):
                job = owner.job(body)['jobId']
                result = owner.wait(job, 120)
                assert result['pack']['objectCount'] > 0
                owner.call('POST', '/jobs/'+job+'/cancel')
                assert owner.call('GET', '/jobs/'+job)['status']=='SUCCEEDED'
                owner.verify_downloads(result)
                report = next(a for a in result['artifacts'] if a['name'].endswith('verification.json'))
                url = owner.call('POST', f'/jobs/{job}/artifacts/{report["id"]}/download')['url']
                with owner.http.open(urllib.parse.urljoin(origin, url)) as f:
                    assert json.load(f)['pack_cached'] == warm
                owner.call('DELETE', '/jobs/'+job)
            owner.call('DELETE', '/uploads/'+upload['fileId'])
    print('PASS: native HTTP contract, owner isolation, share revocation, retries, cancellation and warm cache')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary', type=Path, default=ROOT/'target/release/goat-server')
    check(p.parse_args().binary.resolve())
