use sky::*;

#[test]
fn random_matches_js() {
    for line in include_str!("random.txt").lines() {
        let mut parts = line.split(' ');
        let key = [0; 3].map(|_: i32| parts.next().unwrap().parse::<i64>().unwrap());
        let js: f64 = parts.next().unwrap().parse().unwrap();
        assert!((random(key) - js).abs() < 1e-12, "{key:?}");
    }
}

// the numbers come from the sky program that lies over Discord
#[test]
fn stars_match_overlay() {
    let expected = [
        (1797977973661.25, [0.66125, 0.0, 0.33875, 1.0], [[1547.0823, 238.05, 1.0, 0.0], [1282.4625, 1142.7202, 1.0, 0.0], [977.63385, 13.230007, 1.0, 0.0], [-791.73395, 1037.025, 0.26527762, 0.0], [1449.3, 833.2044, 1.0, 0.0], [-450.37613, 817.11816, 1.0, 0.0]]),
        (1700000000000.0, [1.0, 1.0, 0.0, 0.0], [[118.09812, 719.99994, 1.0, 0.0], [867.92706, 189.00002, 1.0, 0.0], [1617.6, 334.91678, 1.0, 0.0], [1182.0, 1246.8016, 1.0, 0.0], [796.5881, 431.99997, 1.0, 0.0], [356.6875, 785.4546, 1.0, 0.0]]),
        (1893456000123.75, [0.87625, 1.0, 0.12375, 0.0], [[1875.45, 245.58318, 1.0, 0.0], [1697.5875, 457.93878, 1.0, 0.0], [1590.87, 394.8134, 1.0, 0.0], [902.56256, 400.27502, 1.0, 0.0], [919.2285, 701.7, 1.0, 0.0], [224.5835, 1006.11816, 0.45606056, 0.0]]),
    ];
    for (ms, twinkle, stars) in expected {
        assert_eq!(sky_at(ms, 1920.0, 1080.0), Sky { twinkle, stars });
    }
}

#[test]
fn fixed_stars_match_overlay() {
    let hash = |bytes: &[u8]| bytes.iter().fold(0xcbf29ce484222325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x100000001b3));
    for (width, height, still, glows) in [(1920, 1080, 0x40eb1f9f3bc5a87b, 0x10a15de449ec3817), (300, 200, 0xe3c6ab3eeeaa9d84, 0xf2adfb98c5434ab2)] {
        let painted = paint(width, height);
        assert_eq!((hash(&painted.0), hash(&painted.1)), (still, glows));
    }
}
