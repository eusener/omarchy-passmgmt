package app.omapasswd.android.fake

import java.time.Clock
import java.time.Duration
import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset

/** Um relógio que só anda quando o teste manda. */
class TestClock(var instant: Instant = Instant.parse("2026-12-19T12:00:00Z")) : Clock() {
    fun advance(d: Duration) {
        instant = instant.plus(d)
    }

    override fun getZone(): ZoneId = ZoneOffset.UTC
    override fun withZone(zone: ZoneId?): Clock = this
    override fun instant(): Instant = instant
}
