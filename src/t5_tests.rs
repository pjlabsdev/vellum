use super::*;
use crate::vorgriff::Stift;

#[derive(Deserialize)]
struct Soll {
    ein: Vec<u32>,
    dec: Vec<u32>,
    logits: Vec<Vec<f32>>,
    folgen: Vec<Folge>,
}

#[derive(Deserialize)]
struct Folge {
    vorlage: Vec<u32>,
    folge: Vec<u32>,
}

/// Zufallsmodell mit zwei Schichten; die Sollwerte hat das Original (transformers 4.57.6, PyTorch) gerechnet.
/// Erzeugt mit `validation/vergleich/kleines_t5.py`. Die Gewichte sind auf halbe Breite gerundet, wie Vellum sie ablegt; die Sollwerte dazu hat
/// ONNX Runtime 1.29.0 gerechnet, das mit den ungerundeten Gewichten dieselben Werte wie PyTorch liefert.
#[test]
fn rechnet_wie_das_original() {
    let ordner = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/kleines_t5");
    let t = T5::laden(&ordner).unwrap();
    let soll: Soll = serde_json::from_slice(&std::fs::read(ordner.join("soll.json")).unwrap()).unwrap();
    // Auf einmal neben einem falschen Zweig und einzeln mit verworfenen Zweigen muss dasselbe herauskommen.
    let mut auf_einmal = t.stift(&soll.ein).unwrap();
    let alles = auf_einmal.weiter(&soll.dec[..1], &[&[7, 8, 9], &soll.dec[1..]]).unwrap();
    let mut einzeln = t.stift(&soll.ein).unwrap();
    for ((s, d), a) in soll.logits.iter().zip(&soll.dec).zip(alles.chunks(120).take(1).chain(alles.chunks(120).skip(4))) {
        let mit_zweigen = einzeln.weiter(&[*d], &[&[5, 6, 7], &[8]]).unwrap();
        einzeln.behalten(0..0);
        for ist in [&mit_zweigen[..120], a] {
            let groesste = s.iter().zip(ist).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(groesste < 2e-5, "Abweichung {groesste}");
        }
    }
    for f in &soll.folgen {
        let ende = f.folge.last() == Some(&ENDE);
        let ist = t.schreiben(&f.vorlage, 0, 40).unwrap();
        assert_eq!(ist, (f.folge[1..f.folge.len() - usize::from(ende)].to_vec(), ende));
    }
}

#[test]
fn tanh_ist_genau() {
    let weit = (-200_000..=200_000).map(|i| i as f32 * 1e-4).map(|x| (tanh(x) - x.tanh()).abs()).fold(0.0, f32::max);
    assert!(weit < 5e-7, "Abweichung {weit}");
}
