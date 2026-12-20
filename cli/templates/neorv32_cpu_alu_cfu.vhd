-- NEORV32 CFU skeleton. One instruction, one cycle after start.
-- cfu.inc: custom-0 (0001011), funct3 000, funct7 0000100.
-- rd = rs1 + 1. rs2 and rs3 are not operands.
-- Any other encoding does not complete, so the CPU treats it as illegal.
-- Edit this file, the Verilog model, and opcodes.json together.

library ieee;
use ieee.std_logic_1164.all;
use ieee.numeric_std.all;

entity neorv32_cpu_alu_cfu is
  port (
    clk_i    : in  std_ulogic;
    rstn_i   : in  std_ulogic;
    start_i  : in  std_ulogic;
    inst_i   : in  std_ulogic_vector(31 downto 0);
    rs1_i    : in  std_ulogic_vector(31 downto 0);
    rs2_i    : in  std_ulogic_vector(31 downto 0);
    rs3_i    : in  std_ulogic_vector(31 downto 0);
    result_o : out std_ulogic_vector(31 downto 0);
    valid_o  : out std_ulogic
  );
end entity;

architecture neorv32_cpu_alu_cfu_rtl of neorv32_cpu_alu_cfu is
  constant opcode_custom0_c : std_ulogic_vector(6 downto 0) := "0001011";
  constant funct3_inc_c     : std_ulogic_vector(2 downto 0) := "000";
  constant funct7_inc_c     : std_ulogic_vector(6 downto 0) := "0000100";

  signal legal : std_ulogic;
  signal done  : std_ulogic;
  signal res   : std_ulogic_vector(31 downto 0);
begin
  -- rs2 and rs3 are part of the v1.13.8.2 port and are not used.
  legal <= '1' when (inst_i(6 downto 0) = opcode_custom0_c)
                 and (inst_i(14 downto 12) = funct3_inc_c)
                 and (inst_i(31 downto 25) = funct7_inc_c)
                 and (rs2_i(0) = '0' or rs2_i(0) = '1')
                 and (rs3_i(0) = '0' or rs3_i(0) = '1')
           else '0';

  result_reg: process(rstn_i, clk_i)
  begin
    if (rstn_i = '0') then
      done <= '0';
      res  <= (others => '0');
    elsif rising_edge(clk_i) then
      done <= start_i and legal;
      if (start_i = '1') and (legal = '1') then
        res <= std_ulogic_vector(unsigned(rs1_i) + 1);
      end if;
    end if;
  end process;

  result_o <= res;
  valid_o  <= done;
end architecture;
