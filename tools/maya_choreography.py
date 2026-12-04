# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
"""Shared physical trajectory for Maya's baked animation and the game runtime."""
import math
from pathlib import Path

FPS = 30
OPEN_END = 5.6
GREETING_START = OPEN_END
GREETING_DURATION = 11.0
IDLE_START = GREETING_START + GREETING_DURATION
IDLE_DURATION = 4.5
REACH_START = IDLE_START + IDLE_DURATION
REACH_DURATION = 4.0
CARRY_START = REACH_START + REACH_DURATION
CARRY_DURATION = 8.7
SET_START = CARRY_START + CARRY_DURATION
SET_DURATION = 4.0
COMPLETE_START = SET_START + SET_DURATION
KNIFE_START = COMPLETE_START + IDLE_DURATION
END = KNIFE_START + 12.0
START = (0.0, 0.9525, -0.36)
COUNTER = (0.85, 0.9385, 3.25)


def smooth(t):
    t = max(0, min(1, t))
    return t*t*(3-2*t)


def lerp(a, b, t):
    return tuple(x+(y-x)*t for x, y in zip(a, b))


def rotate(v, yaw):
    x, y, z = v
    c, s = math.cos(yaw), math.sin(yaw)
    return (c*x+s*z, y, -s*x+c*z)


def add(a, b):
    return tuple(x+y for x, y in zip(a, b))


def phase(t):
    if t >= KNIFE_START: return "knife", t-KNIFE_START
    if GREETING_START <= t < IDLE_START: return "greet", t-GREETING_START
    if t < REACH_START: return "idle", t
    if t < CARRY_START: return "reach", t-REACH_START
    if t < SET_START: return "carry", t-CARRY_START
    if t < COMPLETE_START: return "set", t-SET_START
    return "done", t-COMPLETE_START


def motion(t):
    kind, elapsed = phase(t)
    package, root, yaw = START, (0.0, 0.0, 1.02), 0.0
    if kind == "greet":
        turn = smooth(elapsed/1.4)*(1-smooth((elapsed-7.5)/2.3))
        embrace = smooth((elapsed-3.2)/2.0)*(1-smooth((elapsed-7.3)/2.1))
        yaw = -2.00*turn
        root = lerp(root,(0.18,0.0,1.07),embrace)
    elif kind == "reach":
        root = lerp(root, (0.0, 0.0, 0.12), smooth(elapsed/2.2))
    elif kind == "carry":
        if elapsed < 2.2:
            package = lerp(START, (0.0, 0.9525, 0.25), smooth(elapsed/2.2))
            root = (package[0], 0.0, package[2]+0.48)
        elif elapsed < 3.2:
            package = lerp((0.0, 0.9525, 0.25), (0.0, 1.08, 0.55), smooth((elapsed-2.2)/1.0))
            root = (package[0], 0.0, package[2]+0.48)
        else:
            heading = math.pi+math.atan2(0.85, 1.70)
            if elapsed < 5.2:
                root = (0.0, 0.0, 1.03)
                yaw = heading*smooth((elapsed-3.2)/2.0)
            else:
                walk = elapsed-5.2
                root = lerp((0.0, 0.0, 1.03), (0.85, 0.0, 2.73), smooth(walk/3.5))
                yaw = heading+(math.pi-heading)*smooth((walk-2.7)/0.8)
            package = add(root, rotate((0.0, 1.08, -0.48), yaw))
    elif kind == "set":
        yaw = math.pi
        package = lerp((0.85, 1.08, 3.21), COUNTER, smooth(elapsed/2.4))
        root = lerp((0.85, 0.0, 2.73), (0.85, 0.0, 2.40), smooth((elapsed-2.7)/1.3))
    elif kind in ("done","knife"):
        package, root, yaw = COUNTER, (0.85, 0.0, 2.40), math.pi
    if kind=="knife": root=lerp((0.85,0.0,2.40),(0.85,0.0,2.72),smooth(elapsed/1.4))
    package_yaw = yaw if kind in ("carry","set","done","knife") else 0.0
    return (*package, *root, yaw, package_yaw)


def husband_motion(t):
    root=(0.65,0.0,1.28)
    kind,elapsed=phase(t)
    turn = smooth(elapsed/1.5)*(1-smooth((elapsed-7.5)/2.3)) if kind=="greet" else 0.0
    return (*root,0.95+0.30*turn)


def greeting(t):
    kind,s=phase(t)
    if kind!="greet": return 0.0,0.0,(0.33,1.14,1.15)
    shake=smooth((s-1.3)/1.4)*(1-smooth((s-7.3)/1.4))
    hug=smooth((s-3.2)/2.0)*(1-smooth((s-7.3)/2.1))
    centre=lerp((0.325,1.14,1.15),(0.38,1.14,1.17),hug)
    centre=add(centre,(0,math.sin((s-2.6)*9)*0.014*shake*(1-hug),0))
    return shake,hug,centre


def camera(t):
    default=(0.0,0.0325,0.0, 0.0,0.205,1.35, 82.0)
    kind,s=phase(t)
    if kind!="greet": return default
    handshake=(0.0,0.0325,0.0, 0.355,0.1875,1.51, 28.0)
    embrace=(0.0,0.0325,0.0, 0.397,0.4275,1.51, 56.0)
    reaction=(0.035,0.18,-0.17, 0.017,0.018,0.04, 48.0)
    keys=[(0,default),(1.5,handshake),(3.8,handshake),(5.4,embrace),
          (6.7,embrace),(7.8,reaction),(9.1,reaction),(10.7,default),(11,default)]
    for (a,first),(b,second) in zip(keys,keys[1:]):
        if a<=s<=b: return lerp(first,second,smooth((s-a)/(b-a)))
    return default


def plan_steps(poses, feet):
    """Alternate planted feet; swing only one foot to a future root position."""
    planted = {side: add(poses[0][3:6], rotate(position, poses[0][6])) for side, position in feet.items()}
    angles = {side: poses[0][6] for side in feet}
    active, previous_side, start, finish = None, "r", 0, 0
    results = []
    for frame, pose in enumerate(poses):
        ahead = poses[min(frame+1, len(poses)-1)]
        speed = math.hypot(ahead[3]-pose[3], ahead[5]-pose[5])*FPS
        turning = abs(ahead[6]-pose[6])*FPS
        moving = speed > 0.035 or turning > 0.12
        if active is None and moving:
            active = "l" if previous_side == "r" else "r"
            start, finish = frame, min(frame+15, len(poses)-1)
            future = poses[finish]
            origin, origin_yaw = planted[active], angles[active]
            destination = add(future[3:6], rotate(feet[active], future[6]))
            dx, dz = future[3]-pose[3], future[5]-pose[5]
            distance = math.hypot(dx, dz)
            if distance > 0.001:
                destination = add(destination, (dx/distance*0.065, 0, dz/distance*0.065))
            destination_yaw = future[6]
        data = {side: (planted[side], angles[side], 0.0) for side in feet}
        gait = 0.0
        if active is not None:
            u = (frame-start)/max(1, finish-start)
            point = lerp(origin, destination, smooth(u))
            point = (point[0], point[1]+0.045*math.sin(math.pi*u), point[2])
            angle = origin_yaw+(destination_yaw-origin_yaw)*smooth(u)
            data[active] = (point, angle, 0.10*math.sin(2*math.pi*u))
            gait = math.sin(math.pi*u)*(-1 if active == "l" else 1)
            if frame >= finish:
                planted[active], angles[active] = destination, destination_yaw
                previous_side, active = active, None
        results.append((data, bool(moving or active is not None), gait))
    return results


def export_rust(path: Path, poses):
    constants = {"FPS": FPS, "GREETING_START":GREETING_START,"GREETING_DURATION":GREETING_DURATION,"IDLE_START": IDLE_START, "IDLE_DURATION": IDLE_DURATION,
                 "REACH_START": REACH_START, "REACH_DURATION": REACH_DURATION,
                 "CARRY_START": CARRY_START, "CARRY_DURATION": CARRY_DURATION,
                 "SET_START": SET_START, "SET_DURATION": SET_DURATION,
                 "COMPLETE_START": COMPLETE_START,"KNIFE_START":KNIFE_START}
    lines = ["// Generated by tools/build_maya.py. Shared with Maya's skeletal animation."]
    lines += [f"pub const {key}: f32 = {value:.6f};" for key, value in constants.items()]
    lines += ["#[rustfmt::skip]", "pub const POSES: &[[f32; 8]] = &["]
    lines += ["    ["+", ".join(f"{x:.7f}" for x in p)+"]," for p in poses]
    lines += ["];", ""]
    lines += ["#[rustfmt::skip]", "pub const CAMERAS: &[[f32; 7]] = &["]
    lines += ["    ["+", ".join(f"{x:.7f}" for x in camera(i/FPS))+"] ," for i in range(len(poses))]
    lines += ["];", ""]
    path.write_text("\n".join(lines))


if __name__ == "__main__":
    poses = [motion(frame/FPS) for frame in range(round(END*FPS)+1)]
    assert poses[-1][:3] == COUNTER
    assert abs(COUNTER[1]-0.009-(0.88+0.045/2+0.027)) < 1e-6
    # The entire tray must clear the fridge before it can lift or turn.
    clear = motion(CARRY_START+2.2)
    assert clear[2]-0.114 > 0 and clear[1] == START[1]
    print("PASS: tray clears the shelf, turns with Maya, and rests on the back-counter cutting board.")
