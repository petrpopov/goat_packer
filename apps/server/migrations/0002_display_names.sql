-- Display the original filename in full; database varchar counts characters, not UTF-8 bytes.
-- Generated download names keep their suffix and also fit a 255-byte filesystem component.
alter table uploads alter column original_name type varchar(255);
alter table queue_jobs alter column original_name type varchar(255);
alter table artifacts alter column download_name type varchar(255);
