package com.goatpacker.web.util

/** Медиана значений (среднее двух средних при чётном числе); null для пустого списка. */
fun List<Double>.median(): Double? {
    if (isEmpty()) return null
    val sorted = sorted()
    val middle = sorted.size / 2
    return if (sorted.size % 2 == 1) sorted[middle] else (sorted[middle - 1] + sorted[middle]) / 2
}
