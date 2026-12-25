// Misst die Spracherkennung von Vellum 1 (sherpa-onnx, Parakeet Primeline, int8 auf der CPU) über deren eigene
// Brücke. Dient nur als Vergleich und ist kein Teil von Vellum 2.
//   vellum1 dylib modellordner threads liste.txt wav-ordner > ausgabe.jsonl
#include "dictate_sherpa_bridge.h"
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <string>
#include <vector>
static std::vector<float> wav(const std::string &p) {
  std::ifstream f(p, std::ios::binary);
  std::vector<char> b((std::istreambuf_iterator<char>(f)), {});
  std::vector<float> s;
  size_t o = 12; int fmt = 1, bits = 16;
  while (o + 8 <= b.size()) {
    uint32_t n; memcpy(&n, &b[o + 4], 4);
    if (!memcmp(&b[o], "fmt ", 4)) { fmt = (uint8_t)b[o + 8]; bits = (uint8_t)b[o + 22]; }
    if (!memcmp(&b[o], "data", 4)) {
      const char *d = &b[o + 8]; size_t e = std::min<size_t>(n, b.size() - o - 8);
      if (fmt == 3 && bits == 32) { s.resize(e / 4); memcpy(s.data(), d, s.size() * 4); }
      else for (size_t i = 0; i + 1 < e; i += 2) { int16_t v; memcpy(&v, d + i, 2); s.push_back(v / 32768.0f); }
      return s;
    }
    o += 8 + n + (n & 1);
  }
  return s;
}
int main(int c, char **a) {
  if (c < 6) return 2;
  std::string m = a[2]; char err[2048] = {0};
  auto *s = dictate_sherpa_session_create(a[1], (m + "/encoder.int8.onnx").c_str(), (m + "/decoder.int8.onnx").c_str(),
      (m + "/joiner.int8.onnx").c_str(), (m + "/tokens.txt").c_str(), "cpu", atoi(a[3]), err, sizeof err);
  if (!s) { fprintf(stderr, "Fehler: %s\n", err); return 1; }
  std::ifstream l(a[4]); std::string z; bool warm = false;
  while (std::getline(l, z)) {
    auto x = wav(std::string(a[5]) + "/" + z);
    if (x.empty()) { fprintf(stderr, "leer: %s\n", z.c_str()); return 1; }
    for (;;) {
      char *t = nullptr; int32_t n = 0;
      auto u = std::chrono::steady_clock::now();
      if (!dictate_sherpa_session_decode(s, x.data(), (int32_t)x.size(), &t, &n, err, sizeof err)) { fprintf(stderr, "Fehler %s: %s\n", z.c_str(), err); return 1; }
      double ms = std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - u).count();
      std::string r;
      for (int i = 0; i < n; i++) { if (t[i] == '"' || t[i] == '\\') r += '\\'; r += t[i] == '\n' ? ' ' : t[i]; }
      dictate_sherpa_free(t);
      if (!warm) { warm = true; continue; }
      printf("{\"datei\":\"%s\",\"sekunden\":%.4f,\"ms\":%.3f,\"text\":\"%s\"}\n", z.c_str(), x.size() / 16000.0, ms, r.c_str());
      break;
    }
  }
  dictate_sherpa_session_destroy(s);
}
