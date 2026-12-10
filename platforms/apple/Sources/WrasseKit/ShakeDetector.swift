// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation

/// Tells a shake from ordinary movement, from the device's user acceleration (gravity removed,
/// in g). A shake is at least three strong jolts that change direction within 0.8 seconds; after
/// one, the detector rests for 1.5 seconds so a long shake opens the form once.
///
/// It is pure, so it is tested with recorded samples; `TriggerMonitor` feeds it from Core
/// Motion. Reading motion needs no permission prompt on iOS.
struct ShakeDetector {
    /// How hard a jolt must be, in g.
    var threshold: Double = 2.0
    /// How many direction-changing jolts make a shake.
    var joltsNeeded = 3
    /// The window they must fall in, in seconds.
    var window: TimeInterval = 0.8
    /// How long to ignore movement after a shake, in seconds.
    var rest: TimeInterval = 1.5

    private var jolts: [(time: TimeInterval, sign: Double)] = []
    private var restingUntil: TimeInterval = -.infinity

    /// Adds one sample; true when it completes a shake.
    mutating func add(x: Double, y: Double, z: Double, at time: TimeInterval) -> Bool {
        guard time >= restingUntil else {
            return false
        }
        let magnitude = (x * x + y * y + z * z).squareRoot()
        guard magnitude >= threshold else {
            return false
        }
        // The dominant axis's sign is the jolt's direction.
        let dominant = [x, y, z].max { abs($0) < abs($1) } ?? 0
        let sign: Double = dominant < 0 ? -1 : 1
        jolts.removeAll { time - $0.time > window }
        if let last = jolts.last, last.sign == sign {
            return false
        }
        jolts.append((time, sign))
        guard jolts.count >= joltsNeeded else {
            return false
        }
        jolts.removeAll()
        restingUntil = time + rest
        return true
    }
}
