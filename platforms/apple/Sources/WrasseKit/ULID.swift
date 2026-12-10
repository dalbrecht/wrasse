// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Security

/// Mints report ids: a ULID from the shell's clock and the system's secure random source, so a
/// retry of the same draft never creates a duplicate report (spec: Report schema).
enum ULID {
    private static let alphabet = Array("0123456789ABCDEFGHJKMNPQRSTVWXYZ")

    /// Why an id could not be minted.
    struct RandomUnavailable: Error, LocalizedError {
        let status: OSStatus

        var errorDescription: String? {
            "Wrasse couldn't get random bytes for a report id (status \(status)); try again."
        }
    }

    /// A ULID for `date`, with fresh randomness.
    static func make(at date: Date) throws -> String {
        var random = [UInt8](repeating: 0, count: 10)
        let status = SecRandomCopyBytes(kSecRandomDefault, random.count, &random)
        guard status == errSecSuccess else {
            throw RandomUnavailable(status: status)
        }
        let milliseconds = UInt64(max(0, date.timeIntervalSince1970 * 1000))
        return encode(milliseconds: milliseconds, random: random)
    }

    /// The 26-character Crockford base32 encoding of a 48-bit time and 80 random bits. Bits
    /// past those widths are ignored.
    static func encode(milliseconds: UInt64, random: [UInt8]) -> String {
        // 16 bytes, big-endian: 6 of time, then 10 of randomness.
        var bytes = (0..<6).map { UInt8(truncatingIfNeeded: milliseconds >> (8 * (5 - $0))) }
        bytes += random.prefix(10)
        bytes += [UInt8](repeating: 0, count: 16 - bytes.count)
        // 26 characters of 5 bits cover 130 bits: the 128 above with two zero bits in front.
        let characters = (0..<26).map { index in
            alphabet[Int(bits(of: bytes, from: index * 5 - 2, count: 5))]
        }
        return String(characters)
    }

    /// `count` bits of `bytes` starting at bit `start` (0 is the top bit of the first byte);
    /// bits before the start of `bytes` read as zero.
    private static func bits(of bytes: [UInt8], from start: Int, count: Int) -> UInt8 {
        var value: UInt8 = 0
        for offset in start..<(start + count) {
            value <<= 1
            guard offset >= 0 else {
                continue
            }
            let byte = bytes[offset / 8]
            value |= (byte >> (7 - offset % 8)) & 1
        }
        return value
    }
}
