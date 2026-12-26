import SwiftUI
import UserNotifications
import WebKit

@main
struct Quotas: App {
    var body: some Scene {
        WindowGroup { Dashboard() }
    }
}

struct Reset: Decodable {
    let id: String
    let title: String
    let time: TimeInterval
    let confirmed: Bool?
    var identifier: String { id + "@" + String(Int(time)) }
}

struct Dashboard: UIViewRepresentable {
    func makeCoordinator() -> Coordinator { Coordinator() }
    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.userContentController.add(context.coordinator, name: "quota")
        let web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = context.coordinator
        let file = Bundle.main.url(forResource: "index", withExtension: "html", subdirectory: "web")!
        web.loadFileURL(file, allowingReadAccessTo: file.deletingLastPathComponent())
        UNUserNotificationCenter.current().delegate = context.coordinator
        return web
    }
    func updateUIView(_ web: WKWebView, context: Context) {}

    final class Coordinator: NSObject, WKScriptMessageHandler, WKNavigationDelegate, UNUserNotificationCenterDelegate {
        private var work: Task<Void, Never>?
        func webView(_ web: WKWebView, decidePolicyFor action: WKNavigationAction,
                     decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            decisionHandler(action.request.url?.isFileURL == true ? .allow : .cancel)
        }
        func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                    withCompletionHandler completion: @escaping (UNNotificationPresentationOptions) -> Void) {
            completion([.banner, .sound])
        }
        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            guard message.frameInfo.isMainFrame, let text = message.body as? String,
                  let rows = try? JSONDecoder().decode([Reset].self, from: Data(text.utf8)) else { return }
            let previous = work
            work = Task {
                await previous?.value
                let center = UNUserNotificationCenter.current()
                let pending = await center.pendingNotificationRequests()
                let ids = Set(rows.map(\.identifier))
                center.removePendingNotificationRequests(withIdentifiers: pending.map(\.identifier).filter { !ids.contains($0) })
                guard !rows.isEmpty,
                      (try? await center.requestAuthorization(options: [.alert, .sound])) == true else { return }
                for row in rows.sorted(by: { $0.time < $1.time }).prefix(60) {
                    let date = Date(timeIntervalSince1970: row.time)
                    if date <= Date() || pending.contains(where: { $0.identifier == row.identifier }) { continue }
                    let body = UNMutableNotificationContent()
                    body.title = row.title
                    body.body = "Expected reset reached. Availability unverified."
                    body.sound = .default
                    var calendar = Calendar(identifier: .gregorian)
                    calendar.timeZone = TimeZone(secondsFromGMT: 0)!
                    let parts = calendar.dateComponents([.timeZone, .year, .month, .day, .hour, .minute, .second], from: date)
                    let trigger = UNCalendarNotificationTrigger(dateMatching: parts, repeats: false)
                    try? await center.add(UNNotificationRequest(identifier: row.identifier, content: body, trigger: trigger))
                }
            }
        }
    }
}
