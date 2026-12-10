// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
import WrasseKit

/// A mission and its crew; fixed data, so every tester sees the same screens.
struct Mission: Identifiable, Hashable {
    let id: String
    let name: String
    let destination: String
    let crew: [String]

    static let all = [
        Mission(
            id: "survey",
            name: "Survey the reef",
            destination: "Outer shelf",
            crew: ["Ada", "Bo", "Chen"]
        ),
        Mission(
            id: "repair",
            name: "Repair the beacon",
            destination: "North buoy",
            crew: ["Dee", "Eli"]
        ),
        Mission(
            id: "count",
            name: "Count the wrasse",
            destination: "Cleaning station",
            crew: ["Fern", "Gus", "Hal", "Ivy"]
        ),
    ]
}

/// The app's home: the missions, a Report a Problem button and Settings.
struct MissionsView: View {
    @Binding var startupProblem: String?
    @State private var isShowingSettings = false

    var body: some View {
        NavigationStack {
            List {
                if let startupProblem {
                    Section {
                        Text(startupProblem)
                            .foregroundStyle(.red)
                    }
                }
                Section("Missions") {
                    ForEach(Mission.all) { mission in
                        NavigationLink(value: mission) {
                            VStack(alignment: .leading) {
                                Text(mission.name)
                                Text(mission.destination)
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            .navigationTitle("Away Team")
            .navigationDestination(for: Mission.self) { mission in
                MissionView(mission: mission)
            }
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Settings", systemImage: "gear") {
                        isShowingSettings = true
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Report a Problem", systemImage: "exclamationmark.bubble") {
                        Wrasse.present()
                    }
                }
            }
            .sheet(isPresented: $isShowingSettings) {
                SettingsView(startupProblem: $startupProblem)
            }
            .onAppear {
                Wrasse.screenChanged("/missions")
            }
        }
    }
}

/// One mission's crew.
struct MissionView: View {
    let mission: Mission

    var body: some View {
        List {
            Section("Destination") {
                Text(mission.destination)
            }
            Section("Crew") {
                ForEach(mission.crew, id: \.self) { member in
                    Label(member, systemImage: "person")
                }
            }
        }
        .navigationTitle(mission.name)
        .onAppear {
            Wrasse.screenChanged("/missions/\(mission.id)")
            Wrasse.log("Opened mission \(mission.id)")
        }
    }
}
