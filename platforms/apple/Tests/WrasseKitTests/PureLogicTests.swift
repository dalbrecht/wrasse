// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Security
import Testing

@testable import WrasseKit

struct WrasseConfigurationTests {
    @Test func shouldWriteTheCoreConfigWithTheTesterToken() throws {
        let queue = URL(fileURLWithPath: "/tmp/wrasse-queue", isDirectory: true)
        let json = try Fixtures.configuration(queue: queue).coreConfigJSON(testerToken: "tok")
        #expect(
            json
                == #"{"app":{"build":"212","channel":"testflight","commit":"9f2c1ab","#
                + #""id":"awayteam","version":"1.4.0"},"endpoint":"http://127.0.0.1:9/","#
                + #""kinds":[],"queue_dir":"/tmp/wrasse-queue/","tester_token":"tok"}"#
        )
    }

    @Test func shouldLeaveTheTokenOutWhenThereIsNone() throws {
        let json = try Fixtures.configuration().coreConfigJSON(testerToken: nil)
        #expect(!json.contains("tester_token"))
    }

    @Test func shouldDefaultTheQueueToApplicationSupport() {
        let configuration = WrasseConfiguration(
            endpoint: URL(fileURLWithPath: "/"),
            appID: "awayteam",
            version: "1",
            build: "1",
            commit: "abc",
            channel: .dev
        )
        #expect(configuration.queueDirectory.path().hasSuffix("Wrasse/queue/"))
        #expect(configuration.isPencilDoubleTapEnabled)
    }
}

struct KeychainTokenStoreTests {
    @Test func shouldNameOneGenericPasswordForTheServiceAndAccount() {
        let query = KeychainTokenStore(service: "dev.example", account: "ann").itemQuery()
        #expect(query[kSecClass as String] as? String == kSecClassGenericPassword as String)
        #expect(query[kSecAttrService as String] as? String == "dev.example")
        #expect(query[kSecAttrAccount as String] as? String == "ann")
        #expect(query.count == 3)
    }

    @Test func shouldKeepTheTokenOnThisDeviceOnly() {
        let attributes = KeychainTokenStore().savedAttributes("tok")
        let accessible = attributes[kSecAttrAccessible as String] as? String
        #expect(accessible == kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly as String)
        #expect(attributes[kSecValueData as String] as? Data == Data("tok".utf8))
    }

    @Test func shouldSayWhatFailedAndWhatToDoNext() {
        let error = KeychainError(status: errSecInteractionNotAllowed, operation: "read")
        let message = error.errorDescription ?? ""
        #expect(message.contains("couldn't read the tester token"))
        #expect(message.contains("enrol the tester again"))
    }
}

struct TriggerGateTests {
    func action(
        _ event: TriggerEvent,
        token: Bool = true,
        presenting: Bool = false,
        pencil: Bool = true
    ) -> TriggerAction {
        TriggerGate.action(
            for: event,
            hasTesterToken: token,
            isPresenting: presenting,
            isPencilDoubleTapEnabled: pencil
        )
    }

    @Test func shouldOpenTheFormOnAShakeWhenATesterTokenIsPresent() {
        #expect(action(.shake) == .present)
        #expect(action(.manual) == .present)
        #expect(action(.pencilDoubleTap) == .present)
    }

    @Test func shouldIgnoreEveryTriggerWithoutATesterToken() {
        for event in [TriggerEvent.shake, .systemScreenshot, .pencilDoubleTap, .manual] {
            #expect(action(event, token: false) == .ignore)
        }
    }

    @Test func shouldOfferAPromptNotTheFormAfterASystemScreenshot() {
        #expect(action(.systemScreenshot) == .offerPrompt)
    }

    @Test func shouldIgnoreTriggersWhileTheFormIsUp() {
        #expect(action(.shake, presenting: true) == .ignore)
        #expect(action(.systemScreenshot, presenting: true) == .ignore)
    }

    @Test func shouldLeavePencilDoubleTapToAnAppThatTurnedItOff() {
        #expect(action(.pencilDoubleTap, pencil: false) == .ignore)
        #expect(action(.shake, pencil: false) == .present)
    }
}

struct ULIDTests {
    @Test func shouldEncodeTimeAndRandomnessInCrockfordBase32() {
        let zero = [UInt8](repeating: 0, count: 10)
        let ones = [UInt8](repeating: 255, count: 10)
        let time: UInt64 = 1_765_359_667_000
        #expect(ULID.encode(milliseconds: time, random: zero) == "01KC3T5HSR0000000000000000")
        #expect(
            ULID.encode(milliseconds: time, random: Array(1...10)) == "01KC3T5HSR041061050R3GG28A"
        )
        #expect(
            ULID.encode(milliseconds: (1 << 48) - 1, random: ones) == "7ZZZZZZZZZZZZZZZZZZZZZZZZZ"
        )
    }

    @Test func shouldMintAFreshIdForTheTriggerTime() throws {
        let first = try ULID.make(at: Fixtures.now)
        let second = try ULID.make(at: Fixtures.now)
        #expect(first.count == 26)
        #expect(first.hasPrefix("01M9C0GHSJ"))
        #expect(first != second)
    }
}

struct ShakeDetectorTests {
    @Test func shouldCallThreeAlternatingJoltsAShake() {
        var detector = ShakeDetector()
        #expect(!detector.add(x: 2.5, y: 0, z: 0, at: 0.0))
        #expect(!detector.add(x: -2.5, y: 0, z: 0, at: 0.2))
        #expect(detector.add(x: 2.5, y: 0, z: 0, at: 0.4))
    }

    @Test func shouldNotCountJoltsInOneDirection() {
        var detector = ShakeDetector()
        for step in 0..<6 {
            #expect(!detector.add(x: 3, y: 0, z: 0, at: Double(step) * 0.1))
        }
    }

    @Test func shouldIgnoreGentleMovementAndSlowJolts() {
        var detector = ShakeDetector()
        #expect(!detector.add(x: 1.2, y: -1, z: 0.5, at: 0.0))
        #expect(!detector.add(x: 2.5, y: 0, z: 0, at: 0.0))
        #expect(!detector.add(x: -2.5, y: 0, z: 0, at: 0.5))
        #expect(!detector.add(x: 2.5, y: 0, z: 0, at: 1.4))
    }

    @Test func shouldRestAfterAShakeSoALongShakeOpensTheFormOnce() {
        var detector = ShakeDetector()
        var shakeSteps: [Int] = []
        for step in 0..<20 {
            let sign: Double = step.isMultiple(of: 2) ? 1 : -1
            if detector.add(x: 0, y: 2.5 * sign, z: 0, at: Double(step) * 0.12) {
                shakeSteps.append(step)
            }
        }
        // The third jolt shakes at 0.24 s and the rest lasts to 1.74 s; jolts from 1.8 s count.
        #expect(shakeSteps == [2, 17])
    }
}

struct TriggerPayloadTests {
    @Test func shouldDescribeTheDeviceAsTheCoreExpects() throws {
        let payload = TriggerPayload(
            now: Fixtures.now,
            id: "01M9C0GHSJ0000000000000000",
            device: Fixtures.device,
            state: ["screen": "trip"]
        )
        #expect(
            try payload.json()
                == #"{"id":"01M9C0GHSJ0000000000000000","now":"2026-12-08T23:41:07.250Z","#
                + #""platform":{"device":"iPhone17,1","locale":"en-US","os":"ios","#
                + #""os_version":"26.1","screen":{"h":874,"orientation":"portrait","#
                + #""scale":3,"w":402},"theme":"dark"},"state":{"screen":"trip"}}"#
        )
    }

    @Test func shouldCallAWideWindowLandscape() {
        var device = Fixtures.device
        (device.width, device.height) = (1180, 820)
        let payload = TriggerPayload(now: Fixtures.now, id: "x", device: device, state: [:])
        #expect(payload.platform.screen.orientation == "landscape")
    }
}
