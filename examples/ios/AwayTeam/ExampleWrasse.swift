// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import WrasseKit

/// Starts Wrasse as an app does at launch: the build's details from Info.plist, the server
/// from Settings (or the build's default, a local `wrangler dev`), and the default form.
@MainActor
enum ExampleWrasse {
    /// The app id the server lists for this example.
    static let appID = "awayteam"
    /// Where Settings keeps a server address that replaces the build's default.
    static let endpointDefaultsKey = "dev.wrasse.example.endpoint"

    /// The server this build points at unless Settings says otherwise.
    static var bundledEndpoint: URL {
        let value = Bundle.main.object(forInfoDictionaryKey: "WrasseEndpoint") as? String
        // The build setting always fills the key; the literal is a last resort that can't fail.
        return value.flatMap(URL.init(string:)) ?? URL(string: "http://localhost:8787")
            ?? URL(fileURLWithPath: "/")
    }

    /// The server reports go to.
    static var endpoint: URL {
        UserDefaults.standard.url(forKey: endpointDefaultsKey) ?? bundledEndpoint
    }

    /// Configures Wrasse and installs the default form.
    ///
    /// - Returns: what went wrong and what to do about it, or nil when Wrasse is running.
    static func start() -> String? {
        let info = Bundle.main.infoDictionary ?? [:]
        let configuration = WrasseConfiguration(
            endpoint: endpoint,
            appID: appID,
            version: info["CFBundleShortVersionString"] as? String ?? "0.0",
            build: info["CFBundleVersion"] as? String ?? "0",
            commit: info["WrasseCommit"] as? String ?? "0000000",
            channel: .dev
        )
        do {
            try Wrasse.configure(configuration)
            WrasseForm.install(appName: "Away Team")
            return nil
        } catch {
            return """
                Wrasse didn't start (\(error.localizedDescription)). Check the server address \
                in Settings, then tap Save.
                """
        }
    }

    /// Points Wrasse at another server and restarts it.
    ///
    /// - Returns: what went wrong, or nil.
    static func use(endpoint text: String) -> String? {
        guard let url = URL(string: text), url.scheme == "http" || url.scheme == "https" else {
            return "Enter the server's full address, starting with https:// or http://."
        }
        UserDefaults.standard.set(url, forKey: endpointDefaultsKey)
        return start()
    }

    /// Saves a tester token from the server's `POST /v1/testers`, which turns the triggers on.
    ///
    /// - Returns: what went wrong, or nil.
    static func enrol(token: String) -> String? {
        do {
            try Wrasse.enrol(testerToken: token.trimmingCharacters(in: .whitespacesAndNewlines))
            return nil
        } catch {
            return """
                That token wasn't accepted (\(error.localizedDescription)). Copy the whole \
                token the server returned for awayteam, then tap Enrol again.
                """
        }
    }
}
