#ifndef CFU_H
#define CFU_H
#include <stdint.h>

/* cfu.inc — custom-0, funct3 0, funct7 4. rd = rs1 + 1. rs2 is x0. */
static inline uint32_t cfu_inc(uint32_t rs1) {
  uint32_t rd;
  __asm__ volatile (".insn r 0x0b, 0, 4, %0, %1, x0" : "=r"(rd) : "r"(rs1));
  return rd;
}

#endif
