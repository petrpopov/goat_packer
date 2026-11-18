package com.goatpacker.web.service.server

import com.goatpacker.web.entity.PlatformEntity
import com.goatpacker.web.entity.QueueStatus
import com.goatpacker.web.model.JobKind
import com.goatpacker.web.repository.DurationStats
import com.goatpacker.web.repository.PlatformRepository
import com.goatpacker.web.repository.QueueJobRepository
import com.goatpacker.web.repository.QueueJobSqlRepository
import com.goatpacker.web.repository.WorkerRepository
import org.springframework.context.annotation.Profile
import org.springframework.stereotype.Service

/** Очередь для статуса: место, оценка ожидания (с) и её причина — для статуса задачи. */
data class WaitEstimate(val position: Long?, val seconds: Long?, val reason: String) {
    /** Нижняя граница диапазона для пользователя. */
    val fromSeconds: Long? get() = seconds?.div(RANGE_LOWER_DIVISOR)

    /** Верхняя граница диапазона для пользователя. */
    val toSeconds: Long? get() = seconds?.let { it * RANGE_UPPER_MULTIPLIER + RANGE_UPPER_PADDING_SECONDS }

    private companion object {
        const val RANGE_LOWER_DIVISOR = 2
        const val RANGE_UPPER_MULTIPLIER = 2
        const val RANGE_UPPER_PADDING_SECONDS = 10
    }
}

/** Состояние очереди на момент запроса: свободные [slots], занятые [running], ожидающие [waiting] и время задач [durations]. */
data class QueueLoad(val slots: Int, val running: Long, val waiting: Long, val paused: Boolean, val durations: DurationStats)

/** Оценка ожидания по медиане последних задач; общая для статуса задачи и для выбора «где считать». */
@Service
@Profile("server")
class QueueWaitEstimator(
    private val jobs: QueueJobRepository,
    private val platform: PlatformRepository,
    private val workers: WorkerRepository,
    private val queueSql: QueueJobSqlRepository,
) {
    /** Срез очереди; [precision] сужает выборку времён задач упаковки (null — любая). */
    fun load(kind: JobKind, profileId: String, precision: String? = null): QueueLoad {
        val config = platform.findById(PlatformEntity.PLATFORM_CONFIG_ID).orElseThrow()
        val configured = if (config.paused) 0 else config.maxParallel
        return QueueLoad(
            slots = minOf(workers.sumFreshCapacity(WorkerNodeService.FRESH_SECONDS), configured),
            running = jobs.countByStatusIn(QueueStatus.OCCUPYING_SLOT),
            waiting = jobs.countByStatusIn(QueueStatus.WAITING),
            paused = config.paused,
            durations = queueSql.recentSuccessDurations(kind, profileId, precision),
        )
    }

    /** Медиана времени задач, если мер достаточно для оценки. */
    fun medianSeconds(load: QueueLoad): Double? = load.durations.medianSeconds?.takeIf { load.durations.samples >= MIN_SAMPLES_FOR_ESTIMATE }

    /** Место и ожидание задачи, перед которой [ahead] ожидающих (null — задача уже не ждёт: места и оценки нет). */
    fun estimate(load: QueueLoad, ahead: Long?): WaitEstimate {
        val median = medianSeconds(load)
        val estimate = if (ahead != null && load.slots > 0 && median != null) {
            (((ahead + load.running).toDouble() / load.slots) * median).toLong().coerceAtLeast(0)
        } else {
            null
        }
        val reason = when {
            load.slots == 0 -> "Нет доступных исполнителей или очередь на паузе"
            estimate == null -> "Недостаточно измерений для надёжной оценки"
            else -> "Приблизительно по медиане последних задач; фактическое время может отличаться"
        }
        return WaitEstimate(ahead?.plus(1), estimate, reason)
    }

    companion object {
        const val MIN_SAMPLES_FOR_ESTIMATE = 5
    }
}
