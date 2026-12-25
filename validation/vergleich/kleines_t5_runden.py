"""Rundet die Gewichte des kleinen Zufallsmodells auf halbe Breite und rechnet die Sollwerte mit ONNX Runtime neu.

python kleines_t5_runden.py ../../tests/kleines_t5 (nach kleines_t5.py). Nur Messlatte, kein Teil von Vellum.
"""
import onnx, json, numpy as np, onnxruntime as ort
from onnx import numpy_helper as nh
import sys
z = sys.argv[1] + '/'
def runden(f):
    m=onnx.load(z+f)
    for i in m.graph.initializer:
        if i.data_type==1:
            a=nh.to_array(i); 
            if a.size>1: i.CopyFrom(nh.from_array(a.astype(np.float16).astype(np.float32),i.name))
    onnx.save(m,z+f)
alt=json.load(open(z+'soll.json'))
def lauf():
    e=ort.InferenceSession(z+'encoder_model.onnx'); d=ort.InferenceSession(z+'decoder_model.onnx')
    dn=[i.name for i in d.get_inputs()]
    def enc(v):
        a=np.array([v],np.int64); return a,e.run(None,{'input_ids':a,'attention_mask':np.ones_like(a)})[0]
    def dec(h,a,ids):
        return d.run(['logits'],{k:v for k,v in {'input_ids':np.array([ids],np.int64),'encoder_hidden_states':h,'encoder_attention_mask':np.ones_like(a)}.items() if k in dn})[0][0]
    a,h=enc(alt['ein']); L=dec(h,a,alt['dec'])
    F=[]
    for f in alt['folgen']:
        a,h=enc(f['vorlage']); s=[0]
        while len(s)<41 and (len(s)==1 or s[-1]!=1): s.append(int(dec(h,a,s)[-1].argmax()))
        F.append(s)
    return L,F
L,F=lauf()
print('Kontrolle mit alten Gewichten:',np.abs(L-np.array(alt['logits'])).max(),sum(f==g['folge'] for f,g in zip(F,alt['folgen'])),'von',len(F))
runden('encoder_model.onnx');runden('decoder_model.onnx')
L,F=lauf()
print('mit Ende',sum(f[-1]==1 for f in F))
alt['logits']=[[round(float(x),6) for x in r] for r in L]
for g,f in zip(alt['folgen'],F): g['folge']=f
json.dump(alt,open(z+'soll.json','w'))
