package com.goatpacker.web.service.runner

import com.fasterxml.jackson.databind.ObjectMapper
import com.goatpacker.web.model.PackerBenchmark
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test

/** Строка `--benchmark` пакера: берётся именно она, соседние строки вывода и неполные данные не мешают. */
class BenchmarkOutputTest {
    private val mapper = ObjectMapper()

    private val line = """{"event":"benchmark","seconds":1.685,"geometry_seconds":1.323,"pack_seconds":0.362,"threads":2,"check":484815}"""

    @Test
    fun `секунды и потоки берутся из строки benchmark среди прочего вывода`() {
        val output = "warming up\n{\"event\":\"stage\",\"id\":\"x\"}\n$line\ndone\n"
        assertEquals(PackerBenchmark(1.685, 2), BenchmarkOutput.parse(mapper, output))
    }

    @Test
    fun `без строки benchmark или с битым json результата нет`() {
        assertNull(BenchmarkOutput.parse(mapper, ""))
        assertNull(BenchmarkOutput.parse(mapper, "{\"event\":\"stage\"}\n{not json"))
    }

    @Test
    fun `нулевые секунды или потоки не считаются измерением`() {
        assertNull(BenchmarkOutput.parse(mapper, """{"event":"benchmark","seconds":0.0,"threads":2}"""))
        assertNull(BenchmarkOutput.parse(mapper, """{"event":"benchmark","seconds":1.2}"""))
    }
}
