"""Baut das kleine Zufallsmodell für den Test in src/t5.rs und die Sollwerte des Originals.

pip install "optimum[onnxruntime]"; python kleines_t5.py ../../tests/kleines_t5
Gemessen mit torch 2.16.0, transformers 4.57.6. Nur Messlatte, kein Teil von Vellum.
"""
import json, os, random, shutil, sys, tempfile
import torch
from transformers import T5Config, T5ForConditionalGeneration
from optimum.exporters.onnx import onnx_export_from_model

ziel = sys.argv[1]
torch.manual_seed(7)
random.seed(7)
c = T5Config(vocab_size=120, d_model=48, d_kv=8, d_ff=96, num_layers=2, num_decoder_layers=2, num_heads=6,
             feed_forward_proj="gated-gelu", dense_act_fn="gelu_new", tie_word_embeddings=False,
             decoder_start_token_id=0, eos_token_id=1, pad_token_id=0)
m = T5ForConditionalGeneration(c).eval()
with torch.no_grad():
    for n, p in m.named_parameters():
        p.copy_(1 + 0.2 * torch.randn_like(p) if "layer_norm" in n else torch.randn_like(p) * 0.15)

# Länger als 128 Stücke, damit auch die weitesten Abstandsklassen vorkommen.
ein = [random.randrange(3, 120) for _ in range(149)] + [1]
dec = [0] + [random.randrange(3, 120) for _ in range(39)]
with torch.no_grad():
    punkte = m(input_ids=torch.tensor([ein]), decoder_input_ids=torch.tensor([dec])).logits[0]
    folgen = []
    for _ in range(300):
        v = [random.randrange(3, 120) for _ in range(random.randrange(5, 40))] + [1]
        f = m.generate(torch.tensor([v]), max_new_tokens=40, do_sample=False)[0].tolist()
        folgen.append(dict(vorlage=v, folge=f))
mit = [f for f in folgen if f["folge"][-1] == 1][:6]
ohne = [f for f in folgen if f["folge"][-1] != 1][:6]
print(len(mit), "mit Ende,", len(ohne), "ohne")
os.makedirs(ziel, exist_ok=True)
json.dump(dict(ein=ein, dec=dec, logits=[[round(float(x), 6) for x in z] for z in punkte], folgen=mit + ohne),
          open(f"{ziel}/soll.json", "w"))
with tempfile.TemporaryDirectory() as t:
    onnx_export_from_model(m, t, task="text2text-generation-with-past", do_validation=False)
    for f in ("config.json", "encoder_model.onnx", "decoder_model.onnx"):
        shutil.copy(f"{t}/{f}", ziel)
