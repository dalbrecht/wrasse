// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI

/// Away Team: a small crew-roster app whose only job is to carry Wrasse, the way a real app
/// would, so the capture form can be walked on a device or simulator.
@main
struct AwayTeamApp: App {
    @State private var startupProblem = ExampleWrasse.start()

    var body: some Scene {
        WindowGroup {
            MissionsView(startupProblem: $startupProblem)
        }
    }
}
