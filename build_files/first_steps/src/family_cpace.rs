// CPace on ristretto255 with SHA-512 (draft-irtf-cfrg-cpace), in the
// initiator-responder setting, with explicit key confirmation as the draft
// recommends it. Two computers that typed the same code get the same key,
// and someone without the code gets one guess per run, which ends the run.

use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::Identity;
use sha2::{Digest, Sha512};

const DSI: &[u8] = b"CPaceRistretto255";
/// SHA-512's input block, in bytes
const BLOCK: usize = 128;

/// The length, LEB128, then the bytes
fn prepend_len(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 2);
    let mut length = data.len();
    loop {
        if length < 128 {
            out.push(length as u8);
        } else {
            out.push((length & 0x7f) as u8 | 0x80);
        }
        length >>= 7;
        if length == 0 {
            break;
        }
    }
    out.extend_from_slice(data);
    out
}

pub fn lv_cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.iter().flat_map(|part| prepend_len(part)).collect()
}

fn generator_string(prs: &[u8], ci: &[u8], sid: &[u8]) -> Vec<u8> {
    let zpad = BLOCK.saturating_sub(1 + prepend_len(prs).len() + prepend_len(DSI).len());
    lv_cat(&[DSI, prs, &vec![0; zpad], ci, sid])
}

fn generator(prs: &[u8], ci: &[u8], sid: &[u8]) -> RistrettoPoint {
    let hash: [u8; 64] = Sha512::digest(generator_string(prs, ci, sid)).into();
    RistrettoPoint::from_uniform_bytes(&hash)
}

/// A scalar from 32 random bytes, the bits past 252 cleared
pub fn scalar(mut random: [u8; 32]) -> Scalar {
    random[31] &= 0x0f;
    Scalar::from_bytes_mod_order(random)
}

/// One side's run
pub struct Party {
    y: Scalar,
    sid: Vec<u8>,
    /// This side's message: its point, then its associated data
    pub point: [u8; 32],
    pub data: Vec<u8>,
    initiator: bool,
}

/// The key both sides agree on, and the tags that prove it
pub struct Keys {
    #[cfg(test)]
    pub isk: [u8; 64],
    mac_key: [u8; 64],
    own: Vec<u8>,
    other: Vec<u8>,
}

impl Party {
    /// `prs`: the code; `ci`: what the two programs are; `sid`: the run's
    /// random id, which both know; `data`: what this side says of itself,
    /// sent in clear and bound to the key
    pub fn new(
        prs: &[u8],
        ci: &[u8],
        sid: &[u8],
        data: &[u8],
        random: [u8; 32],
        initiator: bool,
    ) -> Party {
        let y = scalar(random);
        let point = (generator(prs, ci, sid) * y).compress().to_bytes();
        Party {
            y,
            sid: sid.to_vec(),
            point,
            data: data.to_vec(),
            initiator,
        }
    }

    /// The key, from the other side's message; None for a point that is
    /// not one, or the neutral element: the run ends
    pub fn finish(&self, point: &[u8], data: &[u8]) -> Option<Keys> {
        let other = CompressedRistretto::from_slice(point).ok()?.decompress()?;
        let shared = (other * self.y).compress();
        if shared == CompressedRistretto::identity() {
            return None;
        }
        let own = lv_cat(&[&self.point, &self.data]);
        let theirs = lv_cat(&[point, data]);
        let transcript = if self.initiator {
            [own.as_slice(), theirs.as_slice()].concat()
        } else {
            [theirs.as_slice(), own.as_slice()].concat()
        };
        let mut hash = Sha512::new();
        hash.update(lv_cat(&[
            b"CPaceRistretto255_ISK",
            &self.sid,
            shared.as_bytes(),
        ]));
        hash.update(transcript);
        let isk: [u8; 64] = hash.finalize().into();
        let mac_key: [u8; 64] =
            Sha512::digest([b"CPaceMac".as_slice(), &self.sid, &isk].concat()).into();
        Some(Keys {
            #[cfg(test)]
            isk,
            mac_key,
            own,
            other: theirs,
        })
    }
}

impl Keys {
    /// This side's tag, over the message it sent
    pub fn tag(&self) -> [u8; 64] {
        hmac(&self.mac_key, &self.own)
    }

    /// Whether the other side's tag is right (compared in constant time)
    pub fn check(&self, tag: &[u8]) -> bool {
        let expected = hmac(&self.mac_key, &self.other);
        tag.len() == expected.len()
            && expected
                .iter()
                .zip(tag)
                .fold(0u8, |diff, (a, b)| diff | (a ^ b))
                == 0
    }
}

/// HMAC-SHA512 (RFC 2104)
pub fn hmac(key: &[u8], message: &[u8]) -> [u8; 64] {
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..64].copy_from_slice(&Sha512::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.iter().map(|b| b ^ byte).collect::<Vec<u8>>();
    let inner = Sha512::new()
        .chain_update(pad(0x36))
        .chain_update(message)
        .finalize();
    Sha512::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        let text: String = text.split_whitespace().collect();
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    fn bytes32(text: &str) -> [u8; 32] {
        hex(text).try_into().unwrap()
    }

    const CI: &str = "0b415f696e69746961746f720b425f726573706f6e646572";
    const SID: &str = "7e4b4791d6a8ef019b936c79fb7f2c57";
    const YA: &str = "da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08";
    const YB: &str = "d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d";

    /// The draft's test vectors for ristretto255 and SHA-512
    #[test]
    fn the_draft_s_test_vectors() {
        assert_eq!(prepend_len(b""), [0]);
        assert_eq!(prepend_len(&[0; 128])[..2], [0x80, 0x01]);
        assert_eq!(
            lv_cat(&[b"1234", b"5", b"", b"678"]),
            hex("043132333401350003363738")
        );
        let (ci, sid) = (hex(CI), hex(SID));
        let string = generator_string(b"Password", &ci, &sid);
        assert_eq!(string.len(), 170);
        assert_eq!(
            generator(b"Password", &ci, &sid)
                .compress()
                .to_bytes()
                .to_vec(),
            hex("222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56")
        );
        let a = Party::new(b"Password", &ci, &sid, b"ADa", bytes32(YA), true);
        let b = Party::new(b"Password", &ci, &sid, b"ADb", bytes32(YB), false);
        assert_eq!(
            a.point.to_vec(),
            hex("d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157")
        );
        assert_eq!(
            b.point.to_vec(),
            hex("3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258")
        );
        let isk = hex("b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dc
             ae7b35cd2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c
             3fa2068af7900447");
        let keys_a = a.finish(&b.point, b"ADb").unwrap();
        let keys_b = b.finish(&a.point, b"ADa").unwrap();
        assert_eq!(keys_a.isk.to_vec(), isk);
        assert_eq!(keys_b.isk.to_vec(), isk);
        assert!(keys_a.check(&keys_b.tag()));
        assert!(keys_b.check(&keys_a.tag()));
        assert!(!keys_b.check(&keys_b.tag()));
    }

    /// A point that is not one, or the neutral element, ends the run
    #[test]
    fn invalid_points_end_the_run() {
        let a = Party::new(b"1", b"", b"s", b"", bytes32(YA), true);
        let not_a_point = hex("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
        assert!(a.finish(&not_a_point, b"").is_none());
        assert!(a.finish(&[0; 32], b"").is_none());
        assert!(a.finish(&[1; 5], b"").is_none());
    }

    /// Another code, or other data, and the keys differ
    #[test]
    fn a_wrong_code_gives_another_key() {
        let a = Party::new(b"482915", b"ci", b"sid", b"a", bytes32(YA), true);
        let b = Party::new(b"482951", b"ci", b"sid", b"b", bytes32(YB), false);
        let keys_a = a.finish(&b.point, b"b").unwrap();
        let keys_b = b.finish(&a.point, b"a").unwrap();
        assert_ne!(keys_a.isk, keys_b.isk);
        assert!(!keys_a.check(&keys_b.tag()));
        let b = Party::new(b"482915", b"ci", b"sid", b"b", bytes32(YB), false);
        let keys_a = a.finish(&b.point, b"changed").unwrap();
        let keys_b = b.finish(&a.point, b"a").unwrap();
        assert!(!keys_a.check(&keys_b.tag()));
    }

    /// RFC 4231, test cases 2 and 6
    #[test]
    fn hmac_sha512() {
        assert_eq!(
            hmac(b"Jefe", b"what do ya want for nothing?").to_vec(),
            hex(
                "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea250554
                 9758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"
            )
        );
        assert_eq!(
            hmac(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )
            .to_vec(),
            hex(
                "80b24263c7c1a3ebb71493c1dd7be8b49b46d1f41b4aeec1121b013783f8f352
                 6b56d037e05f2598bd0fd2215d6a1e5295e64f73f63f0aec8b915a985d786598"
            )
        );
    }
}
