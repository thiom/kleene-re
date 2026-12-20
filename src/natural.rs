//! Arbitrary-size natural numbers, just enough for counting strings: the
//! number of strings of length n can be as large as 128ⁿ, far beyond u128

use std::fmt;

/// Each limb holds 9 decimal digits, so printing needs no division
const BASE: u64 = 1_000_000_000;

/// A natural number (0, 1, 2, …) stored as base-10⁹ limbs, least
/// significant first, with no leading zero limbs (zero is no limbs)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Natural {
    limbs: Vec<u32>,
}

impl Natural {
    pub(crate) fn zero() -> Self {
        Natural { limbs: Vec::new() }
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// self += other × factor
    pub(crate) fn add_scaled(&mut self, other: &Natural, factor: u32) {
        if factor == 0 || other.is_zero() {
            return;
        }
        if self.limbs.len() < other.limbs.len() {
            self.limbs.resize(other.limbs.len(), 0);
        }
        let mut carry: u64 = 0;
        for i in 0..self.limbs.len() {
            let product = other
                .limbs
                .get(i)
                .map_or(0, |&limb| limb as u64 * factor as u64);
            let sum = self.limbs[i] as u64 + product + carry;
            self.limbs[i] = (sum % BASE) as u32;
            carry = sum / BASE;
            if carry == 0 && i >= other.limbs.len() {
                break;
            }
        }
        while carry > 0 {
            self.limbs.push((carry % BASE) as u32);
            carry /= BASE;
        }
    }
}

impl From<u64> for Natural {
    fn from(mut value: u64) -> Self {
        let mut limbs = Vec::new();
        while value > 0 {
            limbs.push((value % BASE) as u32);
            value /= BASE;
        }
        Natural { limbs }
    }
}

impl fmt::Display for Natural {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.limbs.split_last() {
            None => write!(f, "0"),
            Some((most, rest)) => {
                write!(f, "{}", most)?;
                for limb in rest.iter().rev() {
                    write!(f, "{:09}", limb)?;
                }
                Ok(())
            }
        }
    }
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_numbers() {
        assert_eq!(Natural::zero().to_string(), "0");
        assert_eq!(Natural::from(0).to_string(), "0");
        assert_eq!(Natural::from(42).to_string(), "42");
        assert_eq!(Natural::from(u64::MAX).to_string(), u64::MAX.to_string());
    }

    #[test]
    fn add_scaled() {
        let mut n = Natural::from(5);
        n.add_scaled(&Natural::from(7), 3);
        assert_eq!(n, Natural::from(26));
        // carries across limbs
        let mut n = Natural::from(999_999_999);
        n.add_scaled(&Natural::from(1), 1);
        assert_eq!(n.to_string(), "1000000000");
        // zero factor or zero number changes nothing
        n.add_scaled(&Natural::from(5), 0);
        n.add_scaled(&Natural::zero(), 9);
        assert_eq!(n.to_string(), "1000000000");
    }

    #[test]
    fn powers_beyond_u128() {
        // 2^200 by doubling
        let mut n = Natural::from(1);
        for _ in 0..200 {
            let copy = n.clone();
            n.add_scaled(&copy, 1);
        }
        assert_eq!(
            n.to_string(),
            "1606938044258990275541962092341162602522202993782792835301376"
        );
        // 128^20 = 2^140, by multiplying with add_scaled on a zero
        let mut p = Natural::from(1);
        for _ in 0..20 {
            let mut next = Natural::zero();
            next.add_scaled(&p, 128);
            p = next;
        }
        assert_eq!(p.to_string(), "1393796574908163946345982392040522594123776");
    }

    #[test]
    fn inner_zero_limbs_are_padded() {
        let mut n = Natural::from(1_000_000_000_000_000_001);
        n.add_scaled(&Natural::zero(), 1);
        assert_eq!(n.to_string(), "1000000000000000001");
    }
}

//grcov-excl-stop
