package com.goatpacker.web.dto

/** Очередь сервера: ожидающие и работающие задачи и число свободных для них слотов. */
data class ComputeQueueDto(val waiting: Long, val running: Long, val slots: Int)

/**
 * Серверная часть оценки «где считать». [threadsPerJob] — RAYON_NUM_THREADS задачи, [benchmarkSeconds] — медиана
 * калибровки живых исполнителей, [medianJobSeconds] — медиана удачных упаковок профиля ([samples] — по скольким;
 * null, пока их мало), [estimatedWaitSeconds] — ожидание новой задачи, поставленной сейчас.
 */
data class ComputeEstimateDto(
    val threadsPerJob: Int,
    val benchmarkSeconds: Double?,
    val medianJobSeconds: Double?,
    val samples: Int,
    val queue: ComputeQueueDto,
    val estimatedWaitSeconds: Double?,
    val paused: Boolean,
)
