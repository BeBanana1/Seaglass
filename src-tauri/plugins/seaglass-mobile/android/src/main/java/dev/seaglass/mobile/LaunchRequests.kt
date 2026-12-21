package dev.seaglass.mobile

import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject

/**
 * Requests that open the app on something (#45, moved out of `Playback.kt`): drive mode
 * (gitea#193), a pin (gitea#335), a shared link (gitea#203). They go to Rust through the session's command
 * channel; one received before Rust attached the session (app launched by it) waits until
 * `attach`. Main thread only, like `Playback`.
 */
internal object LaunchRequests {
    private var channel: Channel? = null

    /** Shared text received before Rust plugged in the session (app launched by the share). */
    private var pendingShare: String? = null

    /** Drive mode requested before Rust plugged in the session (app launched by the link). */
    private var pendingDrive = false

    /** Pin requested before Rust plugged in the session (app launched by the shortcut). */
    private var pendingPin: String? = null

    /** "Now playing" requested before Rust plugged in the session (notification, #268). */
    private var pendingNowPlaying = false

    /** Computer link pre-fill requested before Rust plugged in the session (#202). */
    private var pendingComputerLink: Pair<String, String>? = null

    /** The session's command channel (`Playback.attachSession`): sends what was waiting. */
    fun attach(commands: Channel) {
        channel = commands
        pendingPin?.let {
            pendingPin = null
            openPin(it)
        }
        pendingComputerLink?.let { (host, code) ->
            pendingComputerLink = null
            linkComputer(host, code)
        }
        pendingShare?.let {
            pendingShare = null
            share(it)
        }
        if (pendingDrive) {
            pendingDrive = false
            openDrive()
        }
        if (pendingNowPlaying) {
            pendingNowPlaying = false
            openNowPlaying()
        }
    }

    /** Tap on the media notification (gitea#163), on the main thread. */
    fun openNowPlaying() {
        val channel = channel
        if (channel == null) {
            pendingNowPlaying = true
            return
        }
        val o = JSObject()
        o.put("command", "openNowPlaying")
        channel.send(o)
    }

    /** `seaglass://drive` link or app shortcut (gitea#193), on the main thread. */
    fun openDrive() {
        val channel = channel
        if (channel == null) {
            pendingDrive = true
            return
        }
        val o = JSObject()
        o.put("command", "openDrive")
        channel.send(o)
    }

    /** Pin shortcut or `seaglass://pin/<key>` link (gitea#335), on the main thread. */
    fun openPin(key: String) {
        val channel = channel
        if (channel == null) {
            pendingPin = key
            return
        }
        val o = JSObject()
        o.put("command", "openPin")
        o.put("pin", key)
        channel.send(o)
    }

    /** Link received through the "Share" menu (gitea#203), on the main thread. */
    fun share(text: String) {
        val channel = channel
        if (channel == null) {
            pendingShare = text
            return
        }
        val o = JSObject()
        o.put("command", "openLink")
        o.put("text", text)
        channel.send(o)
    }

    /** `seaglass://link?host=…&code=…` from the PC's web remote (#202), on the main thread. */
    fun linkComputer(host: String, code: String) {
        val channel = channel
        if (channel == null) {
            pendingComputerLink = host to code
            return
        }
        val o = JSObject()
        o.put("command", "linkComputer")
        o.put("host", host)
        o.put("code", code)
        channel.send(o)
    }
}
