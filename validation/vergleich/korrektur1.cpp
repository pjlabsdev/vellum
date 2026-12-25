// Rechnet das Korrekturmodell wie Vellum 1: ONNX Runtime, bei jedem Stück der ganze Schreiber von vorn, immer das
// wahrscheinlichste Stück, höchstens 96. Dient nur als Vergleich und ist kein Teil von Vellum 2.
//   korrektur1 modellordner threads < anfragen.txt > antworten.txt
// Eine Zeile Eingabe sind die Kennungen der Anfrage; Ausgabe: Anfrage, Tab, Antwort (ohne Ende), Tab, 1 bei Ende, Tab, ms.
// Übersetzen: clang++ -std=c++17 -O2 -I ORDNER_MIT_KOPFDATEI korrektur1.cpp libsherpa-onnx-c-api.dylib -o korrektur1
#include "onnxruntime_c_api.h"
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>
static const OrtApi *g;
static void ja(OrtStatus *s) { if (s) { fprintf(stderr, "Fehler: %s\n", g->GetErrorMessage(s)); exit(1); } }
static OrtMemoryInfo *ort;
static OrtValue *feld(std::vector<int64_t> &v) {
  int64_t form[2] = {1, (int64_t)v.size()}; OrtValue *w = nullptr;
  ja(g->CreateTensorWithDataAsOrtValue(ort, v.data(), v.size() * 8, form, 2, ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64, &w));
  return w;
}
int main(int c, char **a) {
  if (c < 3) return 2;
  g = OrtGetApiBase()->GetApi(17);
  if (!g) { fprintf(stderr, "Schnittstelle fehlt\n"); return 1; }
  OrtEnv *env; OrtSessionOptions *o; OrtSession *hoerer, *schreiber; OrtAllocator *al;
  ja(g->CreateEnv(ORT_LOGGING_LEVEL_WARNING, "v1", &env)); ja(g->CreateSessionOptions(&o));
  ja(g->SetIntraOpNumThreads(o, atoi(a[2]))); ja(g->SetSessionGraphOptimizationLevel(o, ORT_ENABLE_ALL));
  std::string m = a[1];
  ja(g->CreateSession(env, (m + "/encoder_model.onnx").c_str(), o, &hoerer));
  ja(g->CreateSession(env, (m + "/decoder_model.onnx").c_str(), o, &schreiber));
  ja(g->GetAllocatorWithDefaultOptions(&al)); ja(g->CreateCpuMemoryInfo(OrtArenaAllocator, OrtMemTypeDefault, &ort));
  char *he, *se; ja(g->SessionGetOutputName(hoerer, 0, al, &he)); ja(g->SessionGetOutputName(schreiber, 0, al, &se));
  std::string z; bool warm = false;
  while (std::getline(std::cin, z)) {
    std::vector<int64_t> ein; std::istringstream s(z); for (int64_t x; s >> x;) ein.push_back(x);
    std::vector<int64_t> maske(ein.size(), 1), aus; bool ende = false; double ms = 0;
    for (int lauf = warm ? 1 : 0; lauf < 2; lauf++) {
      auto u = std::chrono::steady_clock::now();
      aus.assign(1, 0); ende = false;
      OrtValue *i = feld(ein), *k = feld(maske), *h = nullptr;
      const char *n1[] = {"input_ids", "attention_mask"}; const OrtValue *w1[] = {i, k};
      ja(g->Run(hoerer, nullptr, n1, w1, 2, &he, 1, &h));
      for (int t = 0; t < 96 && !ende; t++) {
        OrtValue *d = feld(aus), *l = nullptr;
        const char *n2[] = {"input_ids", "encoder_hidden_states", "encoder_attention_mask"}; const OrtValue *w2[] = {d, h, k};
        ja(g->Run(schreiber, nullptr, n2, w2, 3, &se, 1, &l));
        OrtTensorTypeAndShapeInfo *f; int64_t form[3]; float *p;
        ja(g->GetTensorTypeAndShape(l, &f)); ja(g->GetDimensions(f, form, 3)); ja(g->GetTensorMutableData(l, (void **)&p));
        p += (form[1] - 1) * form[2]; int64_t b = 0;
        for (int64_t j = 1; j < form[2]; j++) if (p[j] > p[b]) b = j;
        g->ReleaseTensorTypeAndShapeInfo(f); g->ReleaseValue(l); g->ReleaseValue(d);
        if (b == 1) ende = true; else aus.push_back(b);
      }
      g->ReleaseValue(h); g->ReleaseValue(k); g->ReleaseValue(i);
      ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - u).count();
    }
    warm = true;
    printf("%s\t", z.c_str());
    for (size_t j = 1; j < aus.size(); j++) printf(j > 1 ? " %lld" : "%lld", (long long)aus[j]);
    printf("\t%d\t%.1f\n", ende, ms); fflush(stdout);
  }
}
