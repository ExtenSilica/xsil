// Verilog model of the same CFU as neorv32_cpu_alu_cfu.vhd.
// cfu.inc: custom-0, funct3 0, funct7 4. rd = rs1 + 1.
// The server synthesizes the VHDL. Keep this model in step with it.

module neorv32_cpu_alu_cfu (
  input              clk_i,
  input              rstn_i,
  input              start_i,
  input      [31:0]  inst_i,
  input      [31:0]  rs1_i,
  input      [31:0]  rs2_i,
  input      [31:0]  rs3_i,
  output reg [31:0]  result_o,
  output reg         valid_o
);
  wire legal = (inst_i[6:0] == 7'b0001011)
            && (inst_i[14:12] == 3'b000)
            && (inst_i[31:25] == 7'b0000100);

  always @(posedge clk_i or negedge rstn_i) begin
    if (!rstn_i) begin
      valid_o  <= 1'b0;
      result_o <= 32'b0;
    end else begin
      valid_o <= start_i && legal;
      if (start_i && legal)
        result_o <= rs1_i + 32'd1;
    end
  end

  // rs2 and rs3 are part of the v1.13.8.2 port and are not operands.
  wire _unused = rs2_i[0] ^ rs3_i[0];
endmodule
