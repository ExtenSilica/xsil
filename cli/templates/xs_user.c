/* Skeleton of the standard test. xs_ref is the software. xs_acc is the CFU.
 * Both read little-endian words and write each word plus one.
 * The server supplies xs.h and the measurement window. Do not change
 * the signatures. Mark both functions noinline so the window stays one call. */
#include <stddef.h>
#include <stdint.h>
#include "cfu.h"
#include "xs.h"

static void store_word(uint8_t *out, uint32_t w) {
  out[0] = (uint8_t)w;
  out[1] = (uint8_t)(w >> 8);
  out[2] = (uint8_t)(w >> 16);
  out[3] = (uint8_t)(w >> 24);
}

static uint32_t load_word(const uint8_t *in) {
  return (uint32_t)in[0]
       | ((uint32_t)in[1] << 8)
       | ((uint32_t)in[2] << 16)
       | ((uint32_t)in[3] << 24);
}

__attribute__((noinline))
void xs_ref(const uint8_t *in, size_t n_in, uint8_t *out) {
  size_t i = 0;
  if (n_in < 8) return;
  while (i + 4 <= 8) {
    store_word(out + i, load_word(in + i) + 1u);
    i += 4;
  }
}

__attribute__((noinline))
void xs_acc(const uint8_t *in, size_t n_in, uint8_t *out) {
  size_t i = 0;
  if (n_in < 8) return;
  while (i + 4 <= 8) {
    store_word(out + i, cfu_inc(load_word(in + i)));
    i += 4;
  }
}
