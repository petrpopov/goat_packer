package com.goatpacker.web.service.server

import com.fasterxml.jackson.databind.ObjectMapper
import com.goatpacker.web.config.AppProperties
import com.goatpacker.web.service.runner.BenchmarkOutput
import com.goatpacker.web.service.runner.NativeLauncher
import org.slf4j.LoggerFactory
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.context.annotation.Profile
import org.springframework.stereotype.Component

/**
 * Калибровочная нагрузка пакера на исполнителе: идёт один раз при запуске, в тех же условиях, что и задачи (см.
 * [NativeLauncher.benchmark]); результат сравнивается с прогоном в браузере. Сбой не мешает работе исполнителя.
 */
@Component
@Profile("server")
@ConditionalOnProperty(name = ["platform.worker-enabled"], havingValue = "true")
class WorkerBenchmark(
    private val launcher: NativeLauncher,
    private val nodes: WorkerNodeService,
    private val app: AppProperties,
    private val mapper: ObjectMapper,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    /** Бинарник один во всех образах, поэтому образ любого вида ([runtimeImages]); local-режим образов не имеет. */
    fun measure(workerId: String, bootId: String, runtimeImages: Map<String, String>) {
        runCatching {
            val output = launcher.benchmark(app.packerBinPath.toString(), runtimeImages.values.firstOrNull())
            val result = BenchmarkOutput.parse(mapper, output) ?: error("No benchmark line in the output")
            nodes.storeBenchmark(workerId, bootId, result)
            log.info("event=worker_benchmark workerId={} seconds={} threads={}", workerId, result.seconds, result.threads)
        }.onFailure { log.warn("event=worker_benchmark_failed workerId={} reason={}", workerId, it.message) }
    }
}
