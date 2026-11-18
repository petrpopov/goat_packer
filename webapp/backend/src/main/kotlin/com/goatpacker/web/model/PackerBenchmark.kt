package com.goatpacker.web.model

/** Калибровочная нагрузка пакера: [seconds] стенного времени на [threads] потоках RAYON_NUM_THREADS. */
data class PackerBenchmark(val seconds: Double, val threads: Int)
