package org.nativetavern.app

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import androidx.test.runner.AndroidJUnitRunner
import java.io.File
import java.util.UUID

/** Never run a demo conversation against the user's actual connections or saves. */
class IsolatedRunner : AndroidJUnitRunner() {
    override fun newApplication(cl: ClassLoader, className: String, context: Context): Application =
        super.newApplication(IsolatedApp::class.java.classLoader, IsolatedApp::class.java.name, context)
}

class IsolatedApp : Application() {
    private val testId = "test-" + UUID.randomUUID()
    override fun getDatabasePath(name: String): File =
        if (name == "tavern.db") File(cacheDir, "$testId.db") else super.getDatabasePath(name)

    override fun getSharedPreferences(name: String?, mode: Int): SharedPreferences =
        super.getSharedPreferences(if (name == "model-secrets") testId else name, mode)
}
