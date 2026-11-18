package com.goatpacker.web.service.server

import com.goatpacker.web.repository.DurationStats
import com.goatpacker.web.util.median
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertNull
import org.junit.jupiter.api.Test
import org.mockito.Mockito.mock

/** Оценка ожидания: одна формула для статуса задачи и для выбора «где считать». */
class QueueWaitEstimatorTest {
    private val estimator = QueueWaitEstimator(mock(), mock(), mock(), mock())

    private fun load(slots: Int = 2, running: Long = 2, samples: Int = 10, median: Double? = 30.0) =
        QueueLoad(slots, running, waiting = 3, paused = false, durations = DurationStats(samples, median))

    @Test
    fun `ожидание — очередь впереди и работающие, делённые на слоты, умноженные на медиану`() {
        val wait = estimator.estimate(load(), ahead = 4)
        assertEquals((4 + 2) / 2.0 * 30.0, wait.seconds!!.toDouble())
        assertEquals(5, wait.position)
    }

    @Test
    fun `мало измерений или нет слотов — оценки нет`() {
        assertNull(estimator.estimate(load(samples = QueueWaitEstimator.MIN_SAMPLES_FOR_ESTIMATE - 1), ahead = 1).seconds)
        assertNull(estimator.estimate(load(slots = 0), ahead = 1).seconds)
        assertNull(estimator.medianSeconds(load(samples = 1)))
        assertEquals(30.0, estimator.medianSeconds(load()))
    }

    @Test
    fun `задача, которая уже не ждёт, не получает ни места, ни оценки`() {
        val wait = estimator.estimate(load(), ahead = null)
        assertNull(wait.position)
        assertNull(wait.seconds)
    }

    @Test
    fun `медиана списка — середина или среднее двух средних`() {
        assertNull(emptyList<Double>().median())
        assertEquals(2.0, listOf(3.0, 1.0, 2.0).median())
        assertEquals(2.5, listOf(4.0, 1.0, 2.0, 3.0).median())
    }
}
