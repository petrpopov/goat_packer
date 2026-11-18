package com.goatpacker.web.service.server

import com.goatpacker.web.config.PlatformProperties
import com.goatpacker.web.dto.ComputeEstimateDto
import com.goatpacker.web.dto.ComputeQueueDto
import com.goatpacker.web.exception.badRequest
import com.goatpacker.web.model.JobKind
import com.goatpacker.web.model.PackDefaults
import com.goatpacker.web.service.ProfileService
import org.springframework.context.annotation.Profile
import org.springframework.stereotype.Service

/** Серверная половина выбора «этот компьютер или сервер»: всё берётся из БД и настроек в момент запроса. */
@Service
@Profile("server")
class ComputeEstimateService(
    private val profiles: ProfileService,
    private val waits: QueueWaitEstimator,
    private val nodes: WorkerNodeService,
    private val props: PlatformProperties,
) {
    fun estimate(profileId: String, precision: String): ComputeEstimateDto {
        if (precision !in PRECISIONS) badRequest("Расчёт поддержек: ${PRECISIONS.joinToString(" или ")}")
        val profile = profiles.require(profileId)
        val load = waits.load(JobKind.PACK, profile.dto.id, precision)
        // Новая задача встаёт за всеми ожидающими: тот же расчёт, что у статуса задачи.
        val wait = waits.estimate(load, load.waiting)
        return ComputeEstimateDto(
            threadsPerJob = props.rayonThreads,
            benchmarkSeconds = nodes.medianBenchmarkSeconds(),
            medianJobSeconds = waits.medianSeconds(load),
            samples = load.durations.samples,
            queue = ComputeQueueDto(load.waiting, load.running, load.slots),
            estimatedWaitSeconds = wait.seconds?.toDouble(),
            paused = load.paused,
        )
    }

    private companion object {
        val PRECISIONS = listOf(PackDefaults.PRECISION, PackDefaults.PRECISION_FAST)
    }
}
