#!/usr/bin/perl
# How people lean and look when a walk turns, from a CMU BVH file: the same forward kinematics as cmu_metrics.pl.
# usage: cmu_turn.pl file.bvh   -> speed, turn rate, centripetal acceleration, the trunk's lean into the turn, and how far the pelvis, shoulders and head are turned toward it from the way the body goes
use strict; use warnings; use List::Util qw(sum min max);
my $PI = 3.14159265358979; my $D = 180/$PI; my $SCALE = 0.056444;
my $file = shift; open(my $fh,'<',$file) or die; my @lines = <$fh>; close $fh;
my (@name,@parent,@off,@chan,%index,@stack); my ($cur,$in_end,$i) = (-1,0,0);
for (; $i < @lines; $i++) { my $l = $lines[$i]; $l =~ s/^\s+|\s+$//g; last if $l =~ /^MOTION/;
  if ($l =~ /^(ROOT|JOINT)\s+(\S+)/) { my $n=@name; push @name,$2; push @parent,(@stack?$stack[-1]:-1); push @off,[0,0,0]; push @chan,[]; $index{$2}=$n; $cur=$n; push @stack,$n; $in_end=0; }
  elsif ($l =~ /^End Site/) { $in_end=1 } elsif ($l =~ /^OFFSET\s+(\S+)\s+(\S+)\s+(\S+)/) { $off[$cur]=[$1*$SCALE,$2*$SCALE,$3*$SCALE] unless $in_end }
  elsif ($l =~ /^CHANNELS\s+(\d+)\s+(.*)/) { $chan[$cur]=[split /\s+/,$2] } elsif ($l eq '}') { if ($in_end) { $in_end=0 } else { pop @stack } } }
my ($frames,$dt); for (; $i<@lines; $i++) { if ($lines[$i]=~/^Frames:\s*(\d+)/){$frames=$1} elsif ($lines[$i]=~/^Frame Time:\s*(\S+)/){$dt=$1;$i++;last} }
sub mmul { my ($p,$q)=@_; my @c; for my $r(0..2){for my $s(0..2){$c[$r*3+$s]=$p->[$r*3]*$q->[$s]+$p->[$r*3+1]*$q->[3+$s]+$p->[$r*3+2]*$q->[6+$s]}} \@c }
sub rot { my ($a,$d)=@_; my $t=$d/$D; my($c,$s)=(cos $t,sin $t); return [1,0,0,0,$c,-$s,0,$s,$c] if $a eq 'X'; return [$c,0,$s,0,1,0,-$s,0,$c] if $a eq 'Y'; [$c,-$s,0,$s,$c,0,0,0,1] }
sub mvec { my($m,$v)=@_; [ $m->[0]*$v->[0]+$m->[1]*$v->[1]+$m->[2]*$v->[2], $m->[3]*$v->[0]+$m->[4]*$v->[1]+$m->[5]*$v->[2], $m->[6]*$v->[0]+$m->[7]*$v->[1]+$m->[8]*$v->[2] ] }
my $nj=@name; my (@pos,@rotm);
for my $f (0..$frames-1) { my @v=split ' ',$lines[$i+$f]; my $p=0; my (@wp,@wr);
  for my $j (0..$nj-1) { my $R=[1,0,0,0,1,0,0,0,1]; my @t=@{$off[$j]};
    for my $c (@{$chan[$j]}) { my $val=$v[$p++]; if ($c eq 'Xposition'){$t[0]=$val*$SCALE} elsif($c eq 'Yposition'){$t[1]=$val*$SCALE} elsif($c eq 'Zposition'){$t[2]=$val*$SCALE} else { $R=mmul($R,rot(substr($c,0,1),$val)) } }
    if ($parent[$j]<0) { $wp[$j]=\@t; $wr[$j]=$R } else { my $pj=$parent[$j]; my $o=mvec($wr[$pj],\@t); $wp[$j]=[$wp[$pj][0]+$o->[0],$wp[$pj][1]+$o->[1],$wp[$pj][2]+$o->[2]]; $wr[$j]=mmul($wr[$pj],$R) } }
  $pos[$f]=\@wp; $rotm[$f]=\@wr; }
my $step = int(0.0166666/$dt+0.5); $step=1 if $step<1; my $fps = 1/($dt*$step);
my @fr = grep { $_ % $step == 0 } 0..$frames-1; my $n=@fr; my ($a,$b)=(int(0.15*$n), int(0.85*$n)-1);
sub P { $pos[$fr[$_[0]]][$index{$_[1]}] } sub RM { $rotm[$fr[$_[0]]][$index{$_[1]}] }
sub dot { $_[0][0]*$_[1][0]+$_[0][1]*$_[1][1]+$_[0][2]*$_[1][2] } sub sub3 { [$_[0][0]-$_[1][0],$_[0][1]-$_[1][1],$_[0][2]-$_[1][2]] } sub cross { [ $_[0][1]*$_[1][2]-$_[0][2]*$_[1][1], $_[0][2]*$_[1][0]-$_[0][0]*$_[1][2], $_[0][0]*$_[1][1]-$_[0][1]*$_[1][0] ] }
# travel heading at each frame: the hips' way over half a second either side; turn rate from how it changes
my $half = int(0.25*$fps); my (@hx,@hz,@psi);
for my $f ($a..$b) { my ($p0,$p1)=(P($f-$half,'Hips'),P($f+$half,'Hips')); my ($dx,$dz)=($p1->[0]-$p0->[0],$p1->[2]-$p0->[2]); my $l=sqrt($dx*$dx+$dz*$dz); push @hx,$dx/$l; push @hz,$dz/$l; push @psi, atan2($dx,$dz) }
my $tot=0; for my $k (1..$#psi) { my $d=$psi[$k]-$psi[$k-1]; $d-=2*$PI while $d>$PI; $d+=2*$PI while $d<-$PI; $tot+=$d }
my $secs=($#psi)/$fps; my $omega=$tot/$secs; my $len=0; for my $f ($a+1..$b){ my ($p,$q)=(P($f,'Hips'),P($f-1,'Hips')); $len+=sqrt(($p->[0]-$q->[0])**2+($p->[2]-$q->[2])**2) } my $speed=$len/(($b-$a)/$fps);
my $sign = $omega>=0 ? 1 : -1; my (@lean,@pyaw,@syaw,@hyaw);
for my $k (0..$#psi) { my $f=$a+$k; my @fwd=($hx[$k],0,$hz[$k]); my @left=($hz[$k],0,-$hx[$k]);
  my $hips=P($f,'Hips'); my $head=P($f,'Head'); my $trunk=sub3($head,$hips);
  push @lean, $sign*atan2(dot($trunk,\@left),$trunk->[1])*$D;
  my $yaw = sub { my ($v)=@_; $sign*atan2(dot($v,\@left),dot($v,\@fwd))*$D };
  my $across=sub3(P($f,'RightUpLeg'),P($f,'LeftUpLeg')); push @pyaw, $yaw->(cross([0,1,0],$across));
  my $sh=sub3(P($f,'RightArm'),P($f,'LeftArm')); push @syaw, $yaw->(cross([0,1,0],$sh));
  my $hf=[ @{RM($f,'Head')}[2,5,8] ]; push @hyaw, $yaw->($hf);
}
sub mean { sum(@_)/@_ }
printf "%s: speed %.2f m/s, turn rate %.2f rad/s (%s), centripetal %.2f m/s2, lean predicted by it %.1f deg; trunk leans into the turn by %.1f deg (mean; from %.1f to %.1f); toward the turn from the way the body goes: pelvis %.1f, shoulders %.1f, head %.1f deg\n",
  $file,$speed,abs($omega),($omega>0?'left':'right'),$speed*abs($omega),atan2($speed*abs($omega),9.81)*$D,mean(@lean),min(@lean),max(@lean),mean(@pyaw),mean(@syaw),mean(@hyaw);
