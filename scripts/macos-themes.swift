// Pictures of the themes in macOS's own WebKit, with Apple's fonts (#371): nobody on the project
// owns a Mac. Run by `.github/workflows/macos-themes.yml` on the demo build of the UI.
// Usage: swift scripts/macos-themes.swift <demo build> <folder for the pictures> <theme>...
//
// A real window and `screencapture`: a snapshot asked from WebKit may leave out what the
// compositor draws, blurs included.
import AppKit
import WebKit

let demo = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let out = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
let themes = Array(CommandLine.arguments.dropFirst(3))
let views = [
    ("album", "route=album"), ("dialog", "route=album&palette=1"),
    ("nowplaying", "route=album&nowplaying=1"),
]

/// Serves the build under a scheme of its own, as Tauri does.
final class Files: NSObject, WKURLSchemeHandler {
    let types = [
        "html": "text/html", "js": "text/javascript", "css": "text/css", "svg": "image/svg+xml",
    ]

    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        guard let url = task.request.url else { return }
        let file = demo.appendingPathComponent(url.path == "/" ? "index.html" : url.path)
        let data = try? Data(contentsOf: file)
        let type = types[file.pathExtension] ?? "application/octet-stream"
        let answer = HTTPURLResponse(
            url: url, statusCode: data == nil ? 404 : 200, httpVersion: "HTTP/1.1",
            headerFields: ["Content-Type": type])!
        task.didReceive(answer)
        task.didReceive(data ?? Data())
        task.didFinish()
    }

    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

/// Entrance animations at their end, looping ones on their first frame (as `preview-browser.mjs`).
/// Returns the font lists of the titles, of the technical information and of the numbers.
let still = """
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    const loops = (a) => a.effect?.getTiming().iterations === Infinity;
    await sleep(400);
    for (let i = 0; i < 4; i++) {
      for (const a of document.getAnimations()) {
        if (loops(a) || a.playState === "finished") continue;
        try { a.finish(); } catch { a.cancel(); }
      }
      await sleep(100);
    }
    for (const a of document.getAnimations().filter(loops)) { a.pause(); a.currentTime = 0; }
    document.querySelector(".demo-banner")?.remove();
    await sleep(200);
    const css = getComputedStyle(document.documentElement);
    return ["--display-family", "--meta-family", "--font-mono"].map((n) => css.getPropertyValue(n)).join("|");
    """

enum Fonts {
    static let installed = Set(NSFontManager.shared.availableFontFamilies)
}

/// First family of a CSS list that this Mac has, or a generic one.
func font(_ list: Substring) -> String {
    let names = list.split(separator: ",").map {
        $0.trimmingCharacters(in: CharacterSet(charactersIn: "\"' \n"))
    }
    return names.first { Fonts.installed.contains($0) || !$0.contains(" ") && $0 == $0.lowercased() }
        ?? "none"
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let config = WKWebViewConfiguration()
config.setURLSchemeHandler(Files(), forURLScheme: "preview")
let frame = NSRect(x: 0, y: 0, width: 1280, height: 800)
let window = NSWindow(
    contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
let page = WKWebView(frame: frame, configuration: config)
window.contentView = page
window.orderFrontRegardless()

@MainActor
func capture(_ theme: String, _ view: String, _ query: String) async throws {
    let search = "?theme=\(theme)&\(query)&paused=1&lang=en&eggs=off"
    page.load(URLRequest(url: URL(string: "preview://localhost/\(search)")!))
    let ready =
        "location.search === '\(search)' && document.documentElement.dataset.preview === 'ready'"
    var waited = 0
    while (try? await page.evaluateJavaScript(ready)) as? Bool != true {
        waited += 1
        if waited > 200 { throw CocoaError(.executableLoad) }
        try await Task.sleep(nanoseconds: 100_000_000)
    }
    let result = try await page.callAsyncJavaScript(
        still, arguments: [:], in: nil, contentWorld: .page)
    let shot = Process()
    shot.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
    shot.arguments = [
        "-x", "-o", "-t", "jpg", "-l", String(window.windowNumber),
        out.appendingPathComponent("\(theme)-\(view).jpg").path,
    ]
    try shot.run()
    shot.waitUntilExit()
    if shot.terminationStatus != 0 { throw CocoaError(.fileWriteUnknown) }
    let fonts = (result as? String ?? "").split(separator: "|").map(font)
    print("\(theme) \(view): \(fonts.joined(separator: ", "))")
}

Task { @MainActor in
    var failed = false
    for theme in themes {
        for (view, query) in views {
            do {
                try await capture(theme, view, query)
            } catch {
                failed = true
                print("::error::\(theme) \(view): \(error)")
            }
        }
    }
    exit(failed ? 1 : 0)
}
app.run()
