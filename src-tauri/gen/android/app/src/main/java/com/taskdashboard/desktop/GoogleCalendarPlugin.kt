package com.taskdashboard.desktop

import android.app.Activity
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope

@InvokeArg
class AuthorizeArgs {
  lateinit var scopes: Array<String>
  /** Whether Google may show its account and permission screens. When false, only a silent answer. */
  var interactive: Boolean = false
}

/** Asks Google, through Google Play services, for a short-lived pass to read the person's calendar.
 * Google shows its own account picker and "Allow" screen; Redflow never sees the Google password.
 * Registered from Rust in src-tauri/src/phone/google_calendar.rs. Answers { token } or { needsConsent }. */
@TauriPlugin
class GoogleCalendarPlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun authorize(invoke: Invoke) {
    val args = invoke.parseArgs(AuthorizeArgs::class.java)
    val request = AuthorizationRequest.builder()
      .setRequestedScopes(args.scopes.map { Scope(it) })
      .build()
    Identity.getAuthorizationClient(activity).authorize(request)
      .addOnSuccessListener { result ->
        val pending = result.pendingIntent
        if (result.hasResolution() && pending != null) {
          if (!args.interactive) {
            invoke.resolve(JSObject().put("needsConsent", true))
          } else {
            startIntentSenderForResult(invoke, IntentSenderRequest.Builder(pending.intentSender).build(), "afterConsent")
          }
        } else {
          answer(invoke, result)
        }
      }
      .addOnFailureListener { problem -> invoke.reject(describe(problem)) }
  }

  @ActivityCallback
  fun afterConsent(invoke: Invoke, result: ActivityResult) {
    if (result.resultCode != Activity.RESULT_OK) {
      // Google also closes its screen this way when it refuses (an unregistered app, a blocked
      // account), and then says why in the answer. Only a person backing out is "cancelled".
      val reason = result.data?.let {
        try {
          Identity.getAuthorizationClient(activity).getAuthorizationResultFromIntent(it)
          null
        } catch (problem: ApiException) {
          if (problem.statusCode == CANCELED || problem.statusCode == SIGN_IN_CANCELLED) null else describe(problem)
        } catch (problem: Exception) {
          null
        }
      }
      invoke.reject(reason ?: "The Google connection was cancelled.")
      return
    }
    try {
      answer(invoke, Identity.getAuthorizationClient(activity).getAuthorizationResultFromIntent(result.data))
    } catch (problem: Exception) {
      invoke.reject(describe(problem))
    }
  }

  private fun answer(invoke: Invoke, result: AuthorizationResult) {
    val token = result.accessToken
    if (token == null) {
      invoke.reject("Google didn't give access to the calendar. Try again.")
    } else {
      invoke.resolve(JSObject().put("token", token))
    }
  }

  private fun describe(problem: Exception): String {
    val code = (problem as? ApiException)?.statusCode
    return when (code) {
      // DEVELOPER_ERROR: the app isn't registered as an Android client in the Google Cloud project.
      10 -> "Google doesn't recognize this Redflow yet. Check the Android client in Google Cloud (see docs/google-calendar-setup.md)."
      7 -> "Could not reach Google. Check your internet connection."
      else -> "Google couldn't connect the calendar (${code ?: ""} ${problem.message ?: ""})."
    }
  }

  private companion object {
    /** CommonStatusCodes.CANCELED and GoogleSignInStatusCodes.SIGN_IN_CANCELLED: the person backed out. */
    const val CANCELED = 16
    const val SIGN_IN_CANCELLED = 12501
  }
}
