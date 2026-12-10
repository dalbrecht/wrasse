// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI

/// The server address and the tester token: what a tester sets once.
struct SettingsView: View {
    @Binding var startupProblem: String?
    @State private var endpoint = ExampleWrasse.endpoint.absoluteString
    @State private var token = ""
    @State private var status: String?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Server", text: $endpoint)
                        .keyboardType(.URL)
                        .textContentType(.URL)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Save") {
                        let problem = ExampleWrasse.use(endpoint: endpoint)
                        startupProblem = problem
                        status = problem ?? "Wrasse now sends reports to \(endpoint)."
                    }
                } header: {
                    Text("Server")
                } footer: {
                    Text("A local `wrangler dev` is http://localhost:8787 from the simulator.")
                }
                Section {
                    SecureField("Tester token", text: $token)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button("Enrol") {
                        let problem = ExampleWrasse.enrol(token: token)
                        token = ""
                        status = problem ?? "Enrolled. Shake the device to report a problem."
                    }
                    .disabled(token.isEmpty)
                } header: {
                    Text("Tester")
                } footer: {
                    Text("From the server's POST /v1/testers for awayteam.")
                }
                if let status {
                    Section {
                        Text(status)
                    }
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        dismiss()
                    }
                }
            }
        }
    }
}
