#!/usr/bin/perl
# Walk metrics from a CMU BVH file, defined as example/walklab's are, for a real person's walk.
# usage: metrics.pl file.bvh [from_fraction to_fraction]
use strict; use warnings;
use List::Util qw(min max sum);
my $PI = 3.14159265358979; my $D = 180/$PI;
my ($file, $from, $to) = @ARGV; $from //= 0.2; $to //= 0.8;
my $SCALE = 0.056444;   # CMU units to metres

open(my $fh, '<', $file) or die; my @lines = <$fh>; close $fh;
my (@name, @parent, @off, @chan, %index);
my @stack; my $cur = -1; my $in_end = 0; my $i = 0;
for (; $i < @lines; $i++) {
  my $l = $lines[$i]; $l =~ s/^\s+|\s+$//g;
  last if $l =~ /^MOTION/;
  if ($l =~ /^(ROOT|JOINT)\s+(\S+)/) {
    my $n = scalar @name; push @name, $2; push @parent, (@stack ? $stack[-1] : -1);
    push @off, [0,0,0]; push @chan, []; $index{$2} = $n; $cur = $n; push @stack, $n; $in_end = 0;
  } elsif ($l =~ /^End Site/) { $in_end = 1; }
  elsif ($l =~ /^OFFSET\s+(\S+)\s+(\S+)\s+(\S+)/) { $off[$cur] = [$1*$SCALE,$2*$SCALE,$3*$SCALE] unless $in_end; }
  elsif ($l =~ /^CHANNELS\s+(\d+)\s+(.*)/) { $chan[$cur] = [split /\s+/, $2]; }
  elsif ($l eq '}') { if ($in_end) { $in_end = 0 } else { pop @stack; } }
}
my ($frames, $dt);
for (; $i < @lines; $i++) {
  if ($lines[$i] =~ /^Frames:\s*(\d+)/) { $frames = $1 }
  elsif ($lines[$i] =~ /^Frame Time:\s*(\S+)/) { $dt = $1; $i++; last }
}
my @data; for (my $k = 0; $k < $frames; $k++) { my @v = split /\s+/, ($lines[$i+$k] =~ s/^\s+//r); push @data, \@v; }
my $nj = scalar @name;

sub mmul { my ($ma,$mb)=@_; my @c; for my $r (0..2){ for my $s (0..2){ $c[$r*3+$s] = $ma->[$r*3]*$mb->[$s] + $ma->[$r*3+1]*$mb->[3+$s] + $ma->[$r*3+2]*$mb->[6+$s]; } } return \@c; }
sub rot { my ($axis,$deg)=@_; my $t=$deg/$D; my ($c,$s)=(cos($t),sin($t));
  return [1,0,0, 0,$c,-$s, 0,$s,$c] if $axis eq 'X';
  return [$c,0,$s, 0,1,0, -$s,0,$c] if $axis eq 'Y';
  return [$c,-$s,0, $s,$c,0, 0,0,1]; }
sub mvec { my ($m,$v)=@_; return [ $m->[0]*$v->[0]+$m->[1]*$v->[1]+$m->[2]*$v->[2], $m->[3]*$v->[0]+$m->[4]*$v->[1]+$m->[5]*$v->[2], $m->[6]*$v->[0]+$m->[7]*$v->[1]+$m->[8]*$v->[2] ]; }

# forward kinematics: world positions per frame
my @pos; # [frame][joint] = [x,y,z]
for my $f (0..$frames-1) {
  my @v = @{$data[$f]}; my $p = 0; my @wp; my @wr;
  for my $j (0..$nj-1) {
    my $R = [1,0,0,0,1,0,0,0,1]; my @t = @{$off[$j]};
    for my $c (@{$chan[$j]}) {
      my $val = $v[$p++];
      if ($c eq 'Xposition') { $t[0] = $val*$SCALE } elsif ($c eq 'Yposition') { $t[1] = $val*$SCALE } elsif ($c eq 'Zposition') { $t[2] = $val*$SCALE }
      else { my $ax = substr($c,0,1); $R = mmul($R, rot($ax,$val)); }
    }
    if ($parent[$j] < 0) { $wp[$j] = \@t; $wr[$j] = $R; }
    else { my $pj = $parent[$j]; my $o = mvec($wr[$pj], \@t); $wp[$j] = [ $wp[$pj][0]+$o->[0], $wp[$pj][1]+$o->[1], $wp[$pj][2]+$o->[2] ]; $wr[$j] = mmul($wr[$pj], $R); }
  }
  $pos[$f] = \@wp;
}
# resample to 60 Hz
my $stepn = int(0.016666/$dt + 0.5); $stepn = 1 if $stepn < 1;
my @fr = grep { $_ % $stepn == 0 } 0..$frames-1; my $fps = 1/($dt*$stepn);
my $n = scalar @fr; my $fa = int($from*$n); my $fb = int($to*$n)-1;
sub J { my ($f,$name)=@_; return $pos[$fr[$f]][$index{$name}]; }
sub sub3 { [ $_[0][0]-$_[1][0], $_[0][1]-$_[1][1], $_[0][2]-$_[1][2] ] }
sub dot { $_[0][0]*$_[1][0]+$_[0][1]*$_[1][1]+$_[0][2]*$_[1][2] }
sub len { sqrt(dot($_[0],$_[0])) }
# heading: direction of travel of the hips over the measured segment, level
my $h0 = J($fa,'Hips'); my $h1 = J($fb,'Hips');
my @hv = ($h1->[0]-$h0->[0], 0, $h1->[2]-$h0->[2]); my $hl = len(\@hv); my @heading = map { $_/$hl } @hv;
my $up = [0,1,0]; my @right = ( $heading[1]*0-$heading[2]*1, $heading[2]*0-$heading[0]*0, $heading[0]*1-$heading[1]*0 ); # heading x up
@right = ( $heading[1]*$up->[2]-$heading[2]*$up->[1], $heading[2]*$up->[0]-$heading[0]*$up->[2], $heading[0]*$up->[1]-$heading[1]*$up->[0] );
if (($ARGV[3] // '') eq 'face') {
  # Walking that is not the way the body faces (backwards, aside): the steps and angles are taken against the way it faces, from its hip line.
  my @sum = (0,0,0); for my $f ($fa..$fb) { my $ac = sub3(J($f,'RightUpLeg'),J($f,'LeftUpLeg')); $sum[$_] += $ac->[$_] for 0..2 }
  my @fw = ( $up->[1]*$sum[2]-$up->[2]*$sum[1], $up->[2]*$sum[0]-$up->[0]*$sum[2], $up->[0]*$sum[1]-$up->[1]*$sum[0] ); $fw[1] = 0; my $fl = len(\@fw);
  @heading = map { $_/$fl } @fw;
  @right = ( $heading[1]*$up->[2]-$heading[2]*$up->[1], $heading[2]*$up->[0]-$heading[0]*$up->[2], $heading[0]*$up->[1]-$heading[1]*$up->[0] );
}
my $seconds = ($fb-$fa)/$fps; my $speed = $hl/$seconds;
sub along { dot($_[0], \@heading) } sub across { dot($_[0], \@right) }

# range helpers
sub span { my @x=@_; return (max(@x)-min(@x)); }
# foot contacts: a foot is down when its ankle is near its lowest and slow
my %down; my %lands; my %prints;
for my $side ('Left','Right') {
  my $foot = "${side}Foot"; my $toe = "${side}ToeBase";
  my @ys = map { J($_,$foot)->[1] } $fa..$fb; my $low = min(@ys);
  my @st;
  for my $f ($fa..$fb) {
    my $y = J($f,$foot)->[1]; my $p = J($f,$foot); my $q = J($f > $fa ? $f-1 : $f, $foot);
    my $sp = len(sub3($p,$q))*$fps;
    push @st, ($y < $low + 0.06 || $sp < 0.4) ? 1 : 0;
  }
  $down{$side} = \@st;
  for my $k (1..$#st) { if ($st[$k] && !$st[$k-1]) { push @{$lands{$side}}, $fa+$k; push @{$prints{$side}}, J($fa+$k,$foot); } }
}
my @events; for my $s ('Left','Right') { for my $k (0..$#{$lands{$s}}) { push @events, [$lands{$s}[$k], $s, $prints{$s}[$k]]; } }
@events = sort { $a->[0] <=> $b->[0] } @events;
my ($steps,$stepsum,$widthsum)=(0,0,0);
for my $k (1..$#events) { next if $events[$k][1] eq $events[$k-1][1]; $steps++; my $d = sub3($events[$k][2],$events[$k-1][2]); $stepsum += abs(along($d)); $widthsum += abs(across($d)); }
my ($strides,$stridesum)=(0,0);
for my $s ('Left','Right') { my @p = @{$prints{$s}}; for my $k (1..$#p) { $strides++; $stridesum += abs(along(sub3($p[$k],$p[$k-1]))); } }
my $landings = scalar @events;
my ($stance,$double)=(0,0); my $count = $fb-$fa;
for my $k (0..$count-1) { my $l = $down{Left}[$k]; my $r = $down{Right}[$k]; $stance += $l+$r; $double++ if $l && $r; }

# knee and hip angles
my ($kswing,$kstance)=(0,0); my @hipang;
for my $s ('Left','Right') {
  my @st = @{$down{$s}};
  for my $f ($fa..$fb) {
    my ($hp,$kn,$an) = (J($f,"${s}UpLeg"), J($f,"${s}Leg"), J($f,"${s}Foot"));
    my $u = sub3($hp,$kn); my $v = sub3($an,$kn); my $c = dot($u,$v)/(len($u)*len($v)); $c = 1 if $c>1; $c=-1 if $c<-1;
    my $bend = 180 - acos($c)*$D;
    if ($st[$f-$fa]) { $kstance = $bend if $bend > $kstance } else { $kswing = $bend if $bend > ($kswing//0) }
    my $th = sub3($kn,$hp); push @hipang, atan2(along($th), -$th->[1])*$D;
  }
}
sub acos { my $x=shift; return atan2(sqrt(1-$x*$x), $x); }
# pelvis, shoulders, arm swing
my (@pturn,@ptilt,@sturn,@arm,@rise,@sway,@lean_f,@lean_s);
my $armlen = 0; { my $sum=0; for my $s ('Left','Right'){ for my $f ($fa..$fb){ $sum += len(sub3(J($f,"${s}Hand"),J($f,"${s}Arm"))); } } $armlen = $sum/(2*($fb-$fa+1)); }
my ($path0) = ($h0);
for my $f ($fa..$fb) {
  my $across = sub3(J($f,'RightUpLeg'),J($f,'LeftUpLeg'));
  # CMU: left is +x and forward is +z, so the line from left to right points to our right when heading is +z; take the sign from the heading's cross
  push @pturn, atan2(along($across), across($across))*$D;
  push @ptilt, atan2($across->[1], across($across))*$D;
  my $sh = sub3(J($f,'RightArm'),J($f,'LeftArm'));
  push @sturn, atan2(along($sh), across($sh))*$D;
  my ($hi,$lo)=(-9,9);
  for my $s ('Left','Right') { my $d = sub3(J($f,"${s}Hand"),J($f,"${s}Arm")); my $x = along($d)/$armlen; $x=1 if $x>1; $x=-1 if $x<-1; my $ang = asin2($x)*$D; push @arm, $ang; }
  my $hips = J($f,'Hips'); push @rise, $hips->[1];
  my $lat = across(sub3($hips, $path0)); push @sway, $lat;
  my $trunk = sub3(J($f,'Head'), $hips); push @lean_f, atan2(along($trunk), $trunk->[1])*$D; push @lean_s, across($trunk) ;
}
sub asin2 { my $x=shift; return atan2($x, sqrt(1-$x*$x)); }
# remove the straight drift of the sway line
{ my $nn=scalar @sway; my ($sx,$sy,$sxx,$sxy)=(0,0,0,0); for my $k (0..$nn-1){ $sx+=$k; $sy+=$sway[$k]; $sxx+=$k*$k; $sxy+=$k*$sway[$k]; } my $slope = ($nn*$sxy-$sx*$sy)/($nn*$sxx-$sx*$sx); my $ic = ($sy-$slope*$sx)/$nn; $sway[$_] -= $ic+$slope*$_ for 0..$nn-1; }

# head: drift removed, acceleration rms, jitter
my (@hx,@hy,@hz,@px,@py,@pz);
for my $f ($fa..$fb) { my $h = J($f,'Head'); my $p = J($f,'Hips'); push @hx, along($h); push @hy, $h->[1]; push @hz, across($h); push @px, along($p); push @py, $p->[1]; push @pz, across($p); }
sub detrend { my @x=@_; my $nn=scalar @x; my $sl = ($x[-1]-$x[0])/($nn-1); return map { $x[$_]-$sl*$_ } 0..$nn-1; }
@hx = detrend(@hx); @hz = detrend(@hz); @px = detrend(@px); @pz = detrend(@pz);
sub accel_rms { my @x=@_; my $s=0; my $m=0; my $pk=0; for my $k (1..$#x-1){ my $a2 = ($x[$k+1]-2*$x[$k]+$x[$k-1])*$fps*$fps; $s += $a2*$a2; } return sqrt($s/($#x-1)); }
sub jitter { my ($x,$y,$z)=@_; my $s=0; my $c=0; for my $k (2..$#$x-2){ my @r=(0,0,0); for my $d (-2..2){ $r[0]+=$x->[$k+$d]; $r[1]+=$y->[$k+$d]; $r[2]+=$z->[$k+$d]; } $s += ($x->[$k]-$r[0]/5)**2+($y->[$k]-$r[1]/5)**2+($z->[$k]-$r[2]/5)**2; $c++ } return sqrt($s/$c) }
sub peak3 { my ($x,$y,$z)=@_; my $pk=0; for my $k (1..$#$x-1){ my @a2 = map { ($_->[$k+1]-2*$_->[$k]+$_->[$k-1])*$fps*$fps } ($x,$y,$z); my $l = sqrt($a2[0]**2+$a2[1]**2+$a2[2]**2); $pk = $l if $l>$pk } return $pk }

printf "file %s: %.1f s measured at %.1f Hz, speed %.2f m/s, heading (%.2f %.2f)\n", $file, $seconds, $fps, $speed, $heading[0], $heading[2];
printf "  cadence %.0f steps/min, stride %.2f m, step %.2f m, step width %.3f m (%d steps)\n", $landings/$seconds*60, $stridesum/($strides||1), $stepsum/($steps||1), $widthsum/($steps||1), $steps;
printf "  stance share %.2f, both feet %.2f\n", $stance/(2*$count), $double/$count;
printf "  knee bend peak swing %.0f deg, peak standing %.0f deg; hip flexion %.0f, extension %.0f deg\n", $kswing, $kstance, max(@hipang), -min(@hipang);
printf "  pelvis turn range %.1f deg, tilt side to side range %.1f deg; shoulders turn range %.1f deg; arm swing range %.0f deg (arm %.2f m)\n", span(@pturn), span(@ptilt), span(@sturn), span(@arm), $armlen;
printf "  pelvis rise range %.3f m, sideways range %.3f m; head up %.3f, sideways %.3f, along %.3f m\n", span(@rise), span(@sway), span(@hy), span(@hz), span(@hx);
printf "  trunk lean forward mean %.1f deg (from %.1f to %.1f); head from pelvis sideways range %.3f m\n", sum(@lean_f)/@lean_f, min(@lean_f), max(@lean_f), span(@lean_s);
printf "  head acceleration rms along/up/sideways %.1f %.1f %.1f m/s2 (pelvis %.1f %.1f %.1f), peak %.1f, jitter %.2f mm\n", accel_rms(@hx), accel_rms(@hy), accel_rms(@hz), accel_rms(@px), accel_rms(@py), accel_rms(@pz), peak3(\@hx,\@hy,\@hz), jitter(\@hx,\@hy,\@hz)*1000;
my (@elbow,@abd,@upswing,@handahead,@handout);
for my $f ($fa..$fb) {
  for my $s ('Left','Right') {
    my ($sh,$el,$wr) = (J($f,"${s}Arm"), J($f,"${s}ForeArm"), J($f,"${s}Hand"));
    my $u = sub3($sh,$el); my $v = sub3($wr,$el); my $c = dot($u,$v)/(len($u)*len($v)); $c = 1 if $c>1; $c=-1 if $c<-1;
    push @elbow, 180 - acos($c)*$D;
    my $up = sub3($el,$sh); my $out = ($s eq 'Right' ? 1 : -1) * across($up);
    push @abd, atan2($out, -$up->[1])*$D;
    push @upswing, atan2(along($up), -$up->[1])*$D;
    my $hand = sub3($wr,$sh); push @handahead, along($hand); push @handout, ($s eq 'Right' ? 1 : -1) * across($hand);
  }
}
sub mean { my @x=@_; return sum(@x)/@x; }
my $ground = 9; for my $f ($fa..$fb) { for my $s ('Left','Right') { my $y = J($f,"${s}Foot")->[1]; $ground = $y if $y < $ground } }
my $hips_up = mean(@py) - $ground;
my %kv = (elbow_mean=>mean(@elbow), hips_up=>$hips_up, elbow_min=>min(@elbow), elbow_max=>max(@elbow), abduction_mean=>mean(@abd), upper_swing_mean=>mean(@upswing), upper_swing_range=>span(@upswing), hand_ahead_mean=>mean(@handahead), hand_out_mean=>mean(@handout), speed=>$speed, cadence=>$landings/$seconds*60, stride=>$stridesum/($strides||1), step=>$stepsum/($steps||1), width=>$widthsum/($steps||1),
  knee_swing=>$kswing, hip_flex=>max(@hipang), hip_ext=>-min(@hipang), pelvis_turn=>span(@pturn), pelvis_tilt=>span(@ptilt), shoulders_turn=>span(@sturn), arm_swing=>span(@arm),
  pelvis_rise=>span(@rise), pelvis_sideways=>span(@sway), head_up=>span(@hy), head_sideways=>span(@hz), head_along=>span(@hx), trunk_lean=>sum(@lean_f)/@lean_f, lean_sideways=>span(@lean_s),
  head_a_along=>accel_rms(@hx), head_a_up=>accel_rms(@hy), head_a_side=>accel_rms(@hz), pelvis_a_up=>accel_rms(@py), jitter_mm=>jitter(\@hx,\@hy,\@hz)*1000);
print "KV ", join(" ", map { "$_=$kv{$_}" } sort keys %kv), "\n";
