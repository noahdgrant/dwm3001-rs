/// The secret that both boards know. Everything else is safe to overhear.
///
/// This one is public, so **use your own**, and a different one for every pair of
/// boards. The `secure_lock` and `secure_key` examples of the dev kit share a new
/// one over Bluetooth LE.
pub const SECRET: [u8; 16] = *b"not a secret key";
