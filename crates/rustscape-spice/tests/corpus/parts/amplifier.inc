* An amplifier with one pole and limits at the supplies. All made up.
.subckt amplifier plus minus out gain=100k pole=100 rout=75
rin plus minus 2meg
gm 0 x plus minus {gain/1meg}
rp x 0 1meg
cp x 0 {1/(6.283185307179586*pole*1meg)}
bout y 0 v=min(max(v(x), v(vee) + 1.5), v(vcc) - 1.5)
ro y out {rout}
.ends
