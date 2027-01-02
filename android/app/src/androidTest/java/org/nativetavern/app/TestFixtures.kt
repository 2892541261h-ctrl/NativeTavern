package org.nativetavern.app

import androidx.test.platform.app.InstrumentationRegistry

internal fun testFixtureBytes(name: String): ByteArray =
    InstrumentationRegistry.getInstrumentation().context.assets.open(name).use { it.readBytes() }

internal fun testFixture(name: String): org.json.JSONObject =
    org.json.JSONObject(testFixtureBytes(name).decodeToString())
