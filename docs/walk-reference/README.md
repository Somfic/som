# Real-life walk references

What a person's walk measures, from real motion capture, with the same definitions as the walk lab (`example/walklab`), so the lab's numbers can be put beside them.

**Data:** the CMU Graphics Lab Motion Capture Database (free for all uses, mocap.cs.cmu.edu), in the BVH conversion by B. Hahne (https://github.com/sfd158/cmu-mocap), 22 straight walks of subjects 7, 8, 16, 35, 38 and 39, 120 Hz, units 0.0564 m. The files are not kept here:

```
for f in 035/35_01 ...; do curl -O https://raw.githubusercontent.com/sfd158/cmu-mocap/master/data/$f.bvh; done
perl cmu_metrics.pl 35_01.bvh 0.1 0.9     # the middle 80 % of the clip, resampled to 60 Hz
```

`cmu_metrics.pl` does forward kinematics from the BVH and prints each measure the lab prints (heading = the way the hips travel over the measured part; right = heading x up): speed, step length and width from where the ankles land, the knee's bend, the hip's flexion, pelvis turn and tilt (the line between the hip joints), the shoulders' turn, the arms' swing (angle of shoulder to hand along the way he goes), pelvis rise and sideways range (drift removed), the head's range and its acceleration (second difference at 60 Hz) and jitter (distance from the mean of the five frames about it), the trunk's forward lean (pelvis to head, from the vertical). `cmu_results.txt` is its machine-readable line for each of the 22 clips.

**Caveats:** clips are 2 to 3 seconds, so 2 to 4 steps each; the foot-contact test is crude (the stance and double-support shares it gives are too high, 0.65 and 0.3: not used); subjects 7 and 8 swing their arms very wide (55 to 125 degrees at 1.3 to 1.6 m/s) against 21 to 36 for the rest; the hips' tilt includes what the skeleton fit does (11 to 15 degrees, where the pelvic-frame literature has about 12 to 15 and the world frame 3 to 4).

## What a person measures (13 clips at 1.0 to 1.3 m/s; in brackets the 9 faster ones, 1.3 to 1.7)

| measure | people | note |
|---|---|---|
| step length | 0.59 to 0.72 m (0.60 to 1.00) | |
| step width | 0.10 to 0.12 m | |
| knee's peak bend in the swing | 69 to 81 degrees | |
| hip's peak flexion | 31 to 40 degrees | |
| pelvis turn, range | 8 to 15 degrees (15 to 21) | grows with speed |
| pelvis tilt side to side, range | 11 to 15 degrees | |
| shoulders turn, range | 8 to 22 degrees (6 to 21) | |
| shoulders tilt side to side, range | 4 to 7.5 degrees (9 to 13 above 1.4 m/s) | |
| arm swing, range of a shoulder's angle | 21 to 36 degrees (34 to 125) | |
| elbow bend (180 minus the angle at the elbow) | mean 25 to 30 degrees, over a stride from about 14 to about 38 (5 to 67 for the big swingers); more bent as the arm swings forward | |
| upper arm from the vertical, outward | 1 to 9 degrees on average (usually about 3) | |
| hand ahead of its shoulder, mean | 0.03 to 0.075 m (the upper arm hangs 1 to 5 degrees behind the vertical, the forearm forward) | |
| trunk's forward lean | -2 to 4 degrees, mean about 1 | |
| pelvis rise and fall | 0.033 to 0.046 m (0.045 to 0.106) | |
| pelvis sideways | 0.044 to 0.096 m | |
| head sideways, range | 0.045 to 0.10 m, usually 0.055 to 0.065 | |
| head over the pelvis sideways, range | 0.005 to 0.02 m | the head follows the pelvis |
| head acceleration, rms along / up / sideways | 3 to 6 / 3 to 7 / 1.7 to 4 m/s2 | up is the pelvis's |
| head jitter (off the mean of five frames) | 0.7 to 1.3 mm | |
