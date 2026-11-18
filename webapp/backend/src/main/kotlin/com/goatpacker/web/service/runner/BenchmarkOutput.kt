package com.goatpacker.web.service.runner

import com.fasterxml.jackson.databind.JsonNode
import com.fasterxml.jackson.databind.ObjectMapper
import com.goatpacker.web.model.PackerBenchmark

/**
 * Вывод `colored_3mf_packer --benchmark`: одна JSON-строка с `"event":"benchmark"` в stdout. Другие строки (журнал,
 * предупреждения) могут стоять рядом, поэтому берётся именно эта строка, а не весь вывод.
 */
object BenchmarkOutput {
    const val EVENT = "benchmark"

    /** Калибровка из [output] или null, если подходящей строки нет или в ней нет положительных секунд и потоков. */
    fun parse(mapper: ObjectMapper, output: String): PackerBenchmark? = output.lineSequence()
        .map(String::trim)
        .filter { it.startsWith("{") }
        .mapNotNull { line -> runCatching { mapper.readTree(line) }.getOrNull() }
        .firstOrNull { it.path("event").asText() == EVENT }
        ?.let(::benchmarkOf)

    private fun benchmarkOf(node: JsonNode): PackerBenchmark? {
        val seconds = node.path("seconds").asDouble(0.0)
        val threads = node.path("threads").asInt(0)
        return if (seconds > 0 && threads > 0) PackerBenchmark(seconds, threads) else null
    }
}
