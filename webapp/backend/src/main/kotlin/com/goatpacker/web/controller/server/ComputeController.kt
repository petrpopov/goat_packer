package com.goatpacker.web.controller.server

import com.goatpacker.web.dto.ComputeEstimateDto
import com.goatpacker.web.model.PackDefaults
import com.goatpacker.web.service.ProfileService
import com.goatpacker.web.service.server.ComputeEstimateService
import org.springframework.context.annotation.Profile
import org.springframework.http.MediaType
import org.springframework.web.bind.annotation.GetMapping
import org.springframework.web.bind.annotation.PathVariable
import org.springframework.web.bind.annotation.RequestMapping
import org.springframework.web.bind.annotation.RequestParam
import org.springframework.web.bind.annotation.RestController

/** Данные для выбора «где считать»: оценка сервера и json профиля для пакера, запускаемого в браузере. */
@RestController
@Profile("server")
@RequestMapping("/api/v2")
class ComputeController(
    private val compute: ComputeEstimateService,
    private val profiles: ProfileService,
) {
    @GetMapping("/compute")
    fun estimate(
        @RequestParam profileId: String,
        @RequestParam(defaultValue = PackDefaults.PRECISION) precision: String,
    ): ComputeEstimateDto = compute.estimate(profileId, precision)

    /** Файл `--profile` без обёртки DTO: байт в байт то, что получила бы серверная задача упаковки. */
    @GetMapping("/profiles/{id}/packer-profile", produces = [MediaType.APPLICATION_JSON_VALUE])
    fun packerProfile(@PathVariable id: String, @RequestParam(required = false) slicer: String?): String =
        profiles.packerProfileJson(id, slicer)
}
