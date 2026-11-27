//! IP → network (ASN) table for offer locality ([`wt_core::PeerOrigin`]).
//!
//! Reads the iptoasn.com `ip2asn-combined.tsv` format (public domain): one line per range,
//! `range_start \t range_end \t AS_number \t country_code \t AS_description`, IPv4 and IPv6
//! mixed, ranges sorted and not overlapping. ASN 0 ("Not routed") counts as unknown.

use std::fs;
use std::io;
use std::net::IpAddr;
use std::path::Path;

#[derive(Default)]
pub struct Table {
    v4: Vec<(u32, u32, u32)>,
    v6: Vec<(u128, u128, u32)>,
}

impl Table {
    pub fn load(path: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let table = Self::parse(&text);
        if table.is_empty() {
            return Err(io::Error::other(format!(
                "{}: no ASN ranges found",
                path.display()
            )));
        }
        Ok(table)
    }

    pub fn parse(text: &str) -> Self {
        let mut table = Self::default();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let (Some(start), Some(end), Some(asn)) = (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let Ok(asn) = asn.trim().parse::<u32>() else {
                continue;
            };
            if asn == 0 {
                continue;
            }
            match (start.parse::<IpAddr>(), end.parse::<IpAddr>()) {
                (Ok(IpAddr::V4(a)), Ok(IpAddr::V4(b))) => table.v4.push((a.into(), b.into(), asn)),
                (Ok(IpAddr::V6(a)), Ok(IpAddr::V6(b))) => table.v6.push((a.into(), b.into(), asn)),
                _ => {}
            }
        }
        table.v4.sort_unstable();
        table.v6.sort_unstable();
        table
    }

    pub fn is_empty(&self) -> bool {
        self.v4.is_empty() && self.v6.is_empty()
    }

    pub fn len(&self) -> usize {
        self.v4.len() + self.v6.len()
    }

    /// The ASN of `ip`, 0 if unknown. IPv4-mapped IPv6 addresses are looked up as IPv4.
    pub fn lookup(&self, ip: IpAddr) -> u32 {
        match ip {
            IpAddr::V4(v4) => find(&self.v4, u32::from(v4)),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => find(&self.v4, u32::from(v4)),
                None => find(&self.v6, u128::from(v6)),
            },
        }
    }
}

fn find<T: Ord + Copy>(ranges: &[(T, T, u32)], ip: T) -> u32 {
    // The last range starting at or before `ip`.
    let i = ranges.partition_point(|r| r.0 <= ip);
    match i.checked_sub(1).map(|i| ranges[i]) {
        Some((_, end, asn)) if ip <= end => asn,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "1.0.0.0\t1.0.0.255\t13335\tUS\tCLOUDFLARENET\n\
        1.0.1.0\t1.0.3.255\t0\tNone\tNot routed\n\
        80.24.0.0\t80.39.255.255\t3352\tES\tTELEFONICA_DE_ESPANA\n\
        2a02:9000::\t2a02:91ff:ffff:ffff:ffff:ffff:ffff:ffff\t3352\tES\tTELEFONICA_DE_ESPANA\n\
        garbage line\n";

    #[test]
    fn lookups() {
        let t = Table::parse(SAMPLE);
        assert_eq!(t.len(), 3);
        assert_eq!(t.lookup("1.0.0.7".parse().unwrap()), 13335);
        assert_eq!(t.lookup("1.0.2.1".parse().unwrap()), 0, "not routed");
        assert_eq!(t.lookup("80.31.209.64".parse().unwrap()), 3352);
        assert_eq!(t.lookup("80.40.0.1".parse().unwrap()), 0, "past the range");
        assert_eq!(
            t.lookup("0.0.0.1".parse().unwrap()),
            0,
            "before every range"
        );
        assert_eq!(t.lookup("2a02:9010::1".parse().unwrap()), 3352);
        assert_eq!(t.lookup("::ffff:80.31.209.64".parse().unwrap()), 3352);
    }
}
