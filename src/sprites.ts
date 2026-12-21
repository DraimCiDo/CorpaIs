import type { Mood } from "./Character";
import { mirror, recolor } from "./pixels";

export type EyesAt = { left: number; right?: number; y: number; size: 1 | 2 | 6; color?: string; shine?: string };
export type Pose = string | [string, string];
export type Sprite = {
  body?: Pose;
  poses?: Partial<Record<Mood, Pose | null>>;
  eyes?: EyesAt;
  eyesIn?: Partial<Record<Mood, EyesAt | null>>;
  move?: Partial<Record<Mood, string>>;
  always?: string;
  layers?: Partial<Record<Mood, string>>;
};

const two = (left: number, y: number, more: Partial<EyesAt> = {}): EyesAt => ({ left, right: 14 - left, y, size: 2, color: "K", shine: "W", ...more });
const one = (left: number, y: number, more: Partial<EyesAt> = {}): EyesAt => ({ left, right: 15 - left, y, size: 1, color: "K", ...more });

const CAT = `@2,2
O..........O
OO........OO
OPOOoOOoOOPO
OOOOOooOOOOO
OOOOOOOOOOOO
OOOOOOOOOOOO
OOOOOOOOOOOO
oOOOCCCCOOOo
OOOCCPPCCOOO
oOOCCKKCCOOo
.oOOCCCCOOo.
..oooooooo..`;

const FLAME = `@3,0
....O.....
....OO....
..O.OO....
..OOOOO.O.
.OOOOOOOO.
.OOYYOOOO.
OOYYYYYOOO
OOYYYYYYOO
OYYYYYYYYO
OYYCCCCYYO
OYYCCCCYYO
.OYYCCYYO.
..OOOOOO..`;
const burning = (colors: Record<string, string>): Pose => [recolor(FLAME, colors), recolor(mirror(FLAME), colors)];

const SHELL = `@1,3
...cccc...
.cccccccc.
.ccddddcc.
ccdccccdcc
ccdcddcdcd
ccdcdccdcd
ccdcddddcd
cccdccccdd
.ccccccdd.
...dddd...`;
const SNAIL = "i 2 13 13 2, i 11 10 4 3, i 11 7 1 3, i 14 7 1 3";

const GINGER = `@2,0
...JJJJJJ...
..JJJJJJJJ..
..JJJJJJJJ..
..JJJJJJJJ..
..JJJJJJJJ..
..JJWWWWJj..
...JJJJJj...
.JJJJJJJJJJ.
JWJJJJJJJJWj
.J.JJRRJJ.j.
...JJJJJJ...
...JJNNJJ...
..JJJJJJJJ..
..JJJ..JJj..
..WWW..WWW..`;

const CARROT = "O 7 7 3 1";
const TWIGS = "B 1 10 2 1, B 0 9";
const TWIGS_UP = "B 2 9, B 1 8, B 0 6 1 2, B 13 9, B 14 8, B 15 6 1 2";
const ANTLERS = "T 3 0 1 3, T 1 0 1 2, T 2 2, T 4 3, T 12 0 1 3, T 14 0 1 2, T 13 2, T 11 3";
const ARMS = "Z 3 1 2 6, Z 11 1 2 6, C 3 0 2 1, C 11 0 2 1";
const STEM = "n 7 4 2 5";
const LEAVES = "N 2 2 4 2, N 3 1 3 1, N 5 4 2 1, N 10 1 4 2, N 10 0 3 1, N 9 3 2 1";
const PARENS = "_ 1 5 1 6, _ 2 4, _ 2 11, _ 14 5 1 6, _ 13 4, _ 13 11";
const WHEEL = "G 5 0 6 1, G 3 1 2 1, G 11 1 2 1, G 2 2, G 13 2, G 1 3 1 2, G 14 3 1 2, G 0 5 1 6, G 15 5 1 6, G 1 11 1 2, G 14 11 1 2, G 2 13, G 13 13, G 3 14 2 1, G 11 14 2 1, G 5 15 6 1";
const HEAD = "_ 6 0 4 4, 0 7 1, 0 9 1";
const TRUNK = "_ 7 4 2 6";
const STAND = "_ 6 10 1 5, _ 9 10 1 5";
const FRAME = "G 1 1 14 1, G 1 1 1 14, G 14 1 1 14, D 0 15 16 1";
const ball = (color: string, x: number) => `S ${x} 2 1 8, ${color} ${x} 10 2 2, W ${x} 10, D ${x + 1} 11`;
const LEGS = "G 4 9 1 5, G 11 9 1 5, c 3 14 3 1, c 11 14 3 1";
const MOUTH = "_ 5 9, _ 6 10, _ 7 9 2 1, _ 9 10, _ 10 9";

export const SPRITES: Record<string, Sprite> = {
  tail: {
    body: [`@4,0
...OO...
...OO...
...OO...
...OO...
...OOO..
....OO..
....OOO.
.....OO.
.....OO.
....OOO.
...OOO..
..OOO...
..CC....`, `@4,0
...OO...
...OO...
...OO...
...OO...
..OOO...
..OO....
.OOO....
.OO.....
.OO.....
.OOO....
..OOO...
...OOO..
....CC..`],
    poses: {
      thinking: `@4,0
...OO...
...OO...
...OOO..
....OOO.
.....OO.
.....OO.
.OOOOOO.
.OO.....
.OO.....
.OOOO...
...OO...
........
...CC...
...CC...`,
      done: `@3,0
....OO....
....OO....
....OO....
.OOOOOOOO.
OOO....OOO
OO......OO
OO......OO
OOO....OOO
.OOO..OOO.
..OOOOOO..
...OOCC...
....CC....`,
      alert: `@4,0
...OO...
..OOOO..
.OOOO...
..OOOOO.
OOOOO...
..OOOOOO
OOOOOO..
.OOOOOOO
OOOOOO..
..OOOOOO
.OOOOO..
..OCCCO.
...CC...`,
      sleep: `@4,0
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...OO...
...CC...`,
    },
    layers: {
      music: "free rise: *note 0 6",
      file: "a: *sheet 5 11\nb: *sheet 7 11",
      sleep: "free rise: *z 11 6",
    },
  },
  legs: {
    body: `@1,2
.GGGGGGGGGGGG.
GkkkkkkkkkkkkG
GkkkkkkkkkkkkG
GkkkkkkkkkkkkG
GkkkkkkkkkkkkG
GkkkkkkkkkkkkG
.GGGGGGGGGGGG.`,
    eyes: two(4, 4, { color: "W", shine: "K" }),
    move: { music: "bob", done: "hop" },
    layers: {
      idle: LEGS,
      music: "a: G 4 9 1 5, G 11 9 1 3, c 3 14 3 1, c 11 12 3 1\nb: G 4 9 1 3, G 11 9 1 5, c 3 12 3 1, c 11 14 3 1",
      thinking: "G 4 9 1 5, c 3 14 3 1\na: G 11 9 1 5, c 11 14 3 1\nb: G 11 9 1 5, c 11 13 1 1, c 12 14 2 1\nfree 1: L 5 0\nfree 2: L 7 0\nfree 3: L 9 0",
      done: "G 4 9 1 3, G 11 9 1 3, c 2 12 3 1, c 12 12 3 1\nfree blink: *spark 0 9, *spark 13 9",
      alert: "a: G 3 9 1 2, G 2 11 1 2, c 0 13 3 1, G 12 9 1 2, G 13 11 1 2, c 13 13 3 1\nb: G 6 9 1 5, G 9 9 1 5, c 5 14 3 1, c 9 14 3 1",
      file: `${LEGS}\nfree bob: W 4 -1 7 2, A 5 0 5 1`,
      sleep: "G 3 9 4 1, G 9 9 4 1, c 2 9 1 3, c 13 9 1 3\nfree rise: *z 12 0",
    },
  },
  eyes: {
    body: `@1,4
.WWWW....WWWW.
WWWWWW..WWWWWW
WWWWWW..WWWWWW
WWWWWW..WWWWWW
WWWWWW..WWWWWW
WWWWWL..WWWWWL
.WLLL....WLLL.`,
    poses: { done: null, sleep: null },
    eyes: two(3, 6),
    eyesIn: { music: null, done: two(3, 6, { color: "W" }), sleep: two(3, 7, { color: "G" }), alert: { left: 3, right: 11, y: 7, size: 1, color: "R" } },
    move: { music: "sway", thinking: "", alert: "shake" },
    layers: {
      music: "a: K 3 5 1 4, K 4 5 1 1, K 5 6, K 11 5 1 4, K 12 5, K 13 6\nb: K 4 5 1 4, K 5 5 1 1, K 6 6, K 10 5 1 4, K 11 5, K 12 6",
      thinking: "free 1: L 6 1\nfree 2: L 8 0\nfree 3: L 10 1",
      done: "free blink: P 2 10 2 1, P 12 10 2 1, *spark 6 1",
      alert: "free: R 1 2 5 1, R 10 2 5 1",
      file: "free: *sheet 5 11",
      sleep: "free rise: *z 6 1",
    },
  },
  drop: {
    body: `@3,1
....QQ....
....aa....
...aaaa...
...Qaaa...
..Qaaaaa..
..Qaaaaa..
.Qaaaaaaa.
.Qaaaaaaa.
aaaaaaaaaq
aaaaaaaaaq
aaaaaaaaaq
aaaaaaaaqq
.aaaaaaqq.
..qqqqqq..`,
    poses: {
      sleep: `@0,10
.....Qaaaa......
...Qaaaaaaaaa...
.Qaaaaaaaaaaaqq.
aaaaaaaaaaaaaaqq
.qqqqqqqqqqqqqq.`,
    },
    eyes: two(5, 8),
    eyesIn: { sleep: two(5, 11) },
    layers: {
      idle: "K 7 11 2 1",
      music: "K 7 11 2 2\nfree a: Q 1 3, Q 14 6, Q 0 9\nfree b: Q 1 6, Q 14 3, Q 15 9",
      thinking: "K 8 11\n1: Q 6 12\n2: Q 9 6\n3: Q 7 4\nfree 3: Q 9 0, Q 11 1",
      done: "K 7 11 2 1\nfree a: Q 1 12, Q 14 12, Q 0 9, Q 15 9\nfree b: Q 2 9, Q 13 9, Q 1 6, Q 14 6",
      alert: "K 7 11 2 2, R 4 11, R 11 11\nfree a: L 4 1, L 3 0, L 11 2\nfree b: L 4 0, L 11 1, L 12 0",
      file: "W 5 11 6 3, A 6 12 4 1",
      sleep: "free rise: *z 11 4",
    },
  },
  cat: {
    body: CAT,
    poses: {
      sleep: `@1,6
.........O..O.
...OOOOO.OOOO.
..OOoOOoOOOOOO
.OOOoOOoOKOOKO
.OOOOOOOOOPPOO
OOOOOOOOOCCCCO
OOoooooooooooo
.oOOOOOOOOOOo.`,
    },
    eyes: two(4, 7),
    eyesIn: { sleep: null },
    layers: {
      music: "a 4 4 8 1, a 1 6 2 5, q 1 10 2 1, a 13 6 2 5, q 13 10 2 1\nfree rise: *note 6 -1",
      thinking: "O 9 11 3 4, C 9 11 3 1, o 9 14 3 1\nfree 1: L 5 1\nfree 2: L 7 1\nfree 3: L 9 1",
      done: "free bob: *heart 5 -1",
      alert: "O 1 5, O 0 7 2 1, O 1 9, O 0 11 2 1, O 14 5, O 14 7 2 1, O 14 9, O 14 11 2 1, O 5 3, O 10 3\nfree blink: *bang 7 -2",
      file: "*sheet 5 11",
      sleep: "free rise: *z 1 1",
    },
  },
  ghost: {
    body: `@2,1
...WWWWWW...
..WWWWWWWW..
.WWWWWWWWWW.
.WWWWWWWWWL.
WWWWWWWWWWWL
WWWWWWWWWWWL
WWWWWWWWWWWL
WWWWWWWWWWWL
WWWWWWWWWWWL
WWWWWWWWWWWL
WWWWWWWWWWLL
WWWWWWWWWLLL
WWWWWWWWLLLL`,
    eyes: two(5, 5),
    always: "a: W 2 14 2 1, W 6 14 2 1, L 10 14 2 1\nb: W 4 14 2 1, L 8 14 2 1, L 12 14 2 1",
    move: { idle: "float", thinking: "fade", sleep: "float" },
    layers: {
      idle: "K 7 9 2 1, P 3 8, P 12 8",
      music: "K 7 9 2 2\na: R 0 4 2 2, B 1 6 1 3, R 14 7 2 2, B 14 9 1 3\nb: R 0 7 2 2, B 1 9 1 3, R 14 4 2 2, B 14 6 1 3",
      thinking: "K 8 9\nfree: *ask 13 0",
      done: "S 5 -2 6 3, R 5 0 6 1, S 4 1 8 1, K 6 9 4 1, R 7 10 2 1",
      alert: "K 6 9 4 4, R 7 11 2 2, W 0 4 2 3, W 14 4 2 3",
      file: "*sheet 5 9, L 4 11 1 2, L 10 11 1 2",
      sleep: "A 5 0 6 1, A 4 1 9 2, A 12 3 2 2, W 12 5 3 2, W 3 3 9 1\nfree rise: *z 14 -1",
    },
  },
  robot: {
    body: `@1,0
......RR......
......GG......
..LLLLLLLLLL..
.LLLLLLLLLLLG.
.LLkkkkkkkkGG.
DLkkkkkkkkkkGD
DLkkkkkkkkkkGD
DLkkkkkkkkkkGD
DLkkkkkkkkkkGD
.LLkkkkkkkkGG.
.LGGGGGGGGGGG.
.LGGDDDDDDGGG.
..GDDDDDDDDD..
...SS....SS...`,
    eyes: two(5, 6, { color: "H", shine: undefined }),
    eyesIn: { music: null, thinking: null, done: null, alert: null, sleep: null },
    layers: {
      idle: "blink: r 7 0 2 1",
      music: "a: H 4 7 2 2, H 7 5 2 4, H 10 6 2 3\nb: H 4 5 2 4, H 7 7 2 2, H 10 5 2 4",
      thinking: "h 4 6 2 2, h 7 6 2 2, h 10 6 2 2\n1: H 4 6 2 2\n2: H 7 6 2 2\n3: H 10 6 2 2\nblink: Y 7 0 2 1",
      done: "N 4 6 1 2, N 5 7 1 2, N 6 8 1 2, N 7 7 1 2, N 8 6 1 2, N 9 5 1 2, N 10 4 1 2, N 7 0 2 1",
      alert: "blink: R 7 4 2 3, R 7 8 2 1, R 5 0 6 1",
      file: "k 4 11 8 1\nbob: W 5 11 6 4, A 6 12 4 1, A 6 14 3 1",
      sleep: "S 7 0 2 1\nblink: h 6 7 4 1\nfree rise: *z 12 -1",
    },
  },
  jellyfish: {
    body: `@2,1
....VVVV....
..VIIVVVVV..
.VIVVVVVVVV.
.VVVVVVVVVv.
VVVVVVVVVVVv
VVVVVVVVVVVv
VVVVVVVVVVVv
VVVVVVVVVVvv
vvVvvVvvVvvv`,
    eyes: two(5, 5),
    always: "a: V 3 10 1 2, V 4 12 1 2, V 6 10 1 2, V 5 12 1 3, V 9 10 1 2, V 10 12 1 3, V 12 10 1 2, V 11 12 1 2\nb: V 3 10 1 2, V 2 12 1 2, V 6 10 1 2, V 7 12 1 3, V 9 10 1 2, V 8 12 1 3, V 12 10 1 2, V 13 12 1 2",
    move: { idle: "float", sleep: "" },
    layers: {
      idle: "v 7 8 2 1",
      music: "v 7 8 2 1\na: Y 4 3, U 8 2, P 11 4, N 3 7\nb: P 5 2, N 10 3, Y 12 7, U 3 5",
      thinking: "1: W 5 3 2 1\n2: W 7 3 2 1\n3: W 9 3 2 1",
      done: "p 7 8 2 1\nfree rise: U 0 6, U 1 9, U 15 7, U 14 3, U 2 2",
      alert: "K 7 8 2 1\nfree blink: Y 0 9, Y 1 10, Y 0 11, Y 1 12, Y 0 13, Y 15 9, Y 14 10, Y 15 11, Y 14 12, Y 15 13",
      file: "*sheet 5 10",
      sleep: "free rise: *z 12 -1",
    },
  },
  flame: {
    body: burning({}),
    poses: {
      thinking: burning({ O: "u", Y: "U", C: "W" }),
      alert: burning({ O: "R", Y: "O", C: "Y" }),
      sleep: `@4,10
...o....
..oOo.o.
.oOYOoo.`,
    },
    eyes: two(5, 8),
    eyesIn: { sleep: null },
    always: "B 1 14 14 1, b 2 15 5 1, b 9 15 5 1, B 3 13 3 1, B 10 13 3 1",
    move: { music: "bob" },
    layers: {
      music: "free a: Y 1 4, O 14 2, Y 13 7\nfree b: Y 2 1, O 13 5, Y 1 8",
      thinking: "free rise: U 2 5, U 13 4",
      done: "K 7 11 2 1\nfree: B 12 6 1 1, B 13 5 1 1, B 14 6 2 1\nfree bob: W 12 1 4 4, T 12 4 4 1, T 15 2 1 2",
      alert: "K 7 11 2 2\nfree a: R 1 3 1 2, O 14 1 1 2, R 13 6\nfree b: O 2 6, R 14 4 1 2, O 1 0",
      file: "free bob: *sheet 11 7",
      sleep: "blink: Y 6 12, Y 9 13, R 4 13\nfree rise: D 7 8, D 8 6",
    },
  },
  snowman: {
    body: `@2,0
....SSSS....
....SSSS....
....RRRR....
..SSSSSSSS..
...WWWWWW...
..WWWWWWWL..
..WWWWWWWL..
..WWWWWWWL..
...RRRRRR...
..WWWWRRWL..
.WWWWWrRWWL.
.WWWKWWWWWL.
.WWWWWWWWLL.
.WWWKWWWWLL.
..LLLLLLLL..`,
    eyes: one(5, 5),
    layers: {
      idle: `${CARROT}, ${TWIGS}, B 13 10 2 1, B 15 9`,
      music: `${CARROT}\na: B 1 9 2 1, B 0 7 1 2, B 13 11 2 1, B 15 12\nb: B 1 11 2 1, B 0 12, B 13 9 2 1, B 15 7 1 2`,
      thinking: `${CARROT}, ${TWIGS}, B 11 10 2 1, B 10 9\nfree 1: L 1 3\nfree 2: L 14 1\nfree 3: L 0 6, L 15 5`,
      done: `${CARROT}, ${TWIGS_UP}\nfree bob: W 0 3 2 2, W 14 3 2 2`,
      alert: `${TWIGS_UP}, U 1 15 14 1, U 3 14, U 12 14, K 7 7 2 1\na: O 7 9 3 1\nb: O 7 13 3 1`,
      file: `${CARROT}, B 3 11 2 1, B 11 11 2 1, *sheet 5 9`,
      sleep: `${CARROT}, W 5 -1 6 2, W 4 2 1 1, W 3 2 2 1, W 11 2 2 1\nfree: W 0 14 16 2\nfree rise: *z 13 3`,
    },
  },
  santa: {
    body: `@2,0
.......RRR..
.....RRRRRR.
...RRRRRRrR.
..RRRRRRRrRR
.WWWWWWWWWW.
.WWWWWWWWLL.
.FFFFFFFFFF.
.FFFFFFFFFf.
.WFFFffFFFW.
.WWWWWWWWWW.
.WWWWrrWWWL.
.WWWWWWWWWL.
..WWWWWWWL..
...WWWWWL...
....WWLL....`,
    eyes: one(5, 6),
    layers: {
      idle: "sway: W 13 3 3 3",
      music: "sway: W 13 3 3 3\nfree a: Y 0 9 3 3, y 1 12\nfree b: Y 0 10 3 3, y 2 13",
      thinking: "W 13 3 3 3\na: F 7 11 3 2\nb: F 7 13 3 2\nfree 1: L 0 3\nfree 2: L 1 1\nfree 3: L 3 0",
      done: "W 13 3 3 3\nfree bob: N 9 10 6 5, R 11 10 2 5, R 9 12 6 1, R 10 9, R 13 9",
      alert: "bob: W 13 1 3 3\nK 7 10 2 2\nfree blink: *bang 0 0",
      file: "W 13 3 3 3, T 4 9 8 1, C 5 10 6 6, D 6 11 4 1, D 6 13 3 1, R 9 13, D 6 15 4 1",
      sleep: "R 3 4 10 2, W 3 6 10 2, W 13 5 3 3\nfree rise: *z 1 -1",
    },
    eyesIn: { sleep: null },
  },
  bullfinch: {
    body: `@2,1
....SSSS....
..SSSSSSSS..
.SSSSSSSSSS.
.SSSSSSSSSS.
SSSSSSSSSSSS
GRRRSSSSRRRG
GRRRRSSRRRRG
GRRRRRRRRRRG
DRRRRRRRRRRD
DDRRRRRRRRDD
DDRRRRRRRRDD
.DrRRRRRRrD.
..WrrrrrrW..
...O....O...`,
    eyes: two(5, 3, { color: "W", shine: "K" }),
    layers: {
      idle: "Y 7 5 2 1, y 7 6 2 1",
      music: "a: Y 7 5 2 1, r 7 6 2 1, y 7 7 2 1\nb: Y 7 5 2 1, y 7 6 2 1\nfree rise: *note 12 -1",
      thinking: "Y 8 5 2 1, y 8 6 2 1\nfree: *ask 13 -1",
      done: "Y 7 5 2 1, y 7 6 2 1\na: G 0 4 2 3, G 14 4 2 3, D 1 7, D 14 7\nb: G 0 8 2 3, G 14 8 2 3",
      alert: "Y 7 5 2 1, r 7 6 2 1, y 7 7 2 1, S 4 1, S 7 0 2 1, S 11 1, G 1 5, G 14 5, G 0 7 2 1, G 14 7 2 1, D 1 10, D 14 10",
      file: "Y 7 5 2 1, y 7 6 2 1, W 4 7 8 5, L 5 8, L 6 9, L 10 8, L 9 9, R 7 9 2 2",
      sleep: "y 7 6 2 1, G 1 8 1 3, G 14 8 1 3\nfree rise: *z 12 -2",
    },
  },
  gingerbread: {
    body: GINGER,
    poses: {
      alert: `@2,0
...JJJ......
..JJJJJ.....
..JJJJJJ.J..
..JJJJJJJJ..
..JJJJJJJJ..
..JJWWWWJj..
...JJJJJj...
.JJJJJJJJJJ.
JWJJJJJJJJWj
.J.JJRRJJ.j.
...JJJJJJ...
...JJNNJJ...
..JJJJJJJJ..
..JJJ..JJj..
..WWW..WWW..`,
    },
    eyes: one(5, 2),
    layers: {
      music: "a: J 1 4 2 3, W 1 4 2 1\nb: J 13 4 2 3, W 13 4 2 1\nfree rise: *note 12 -1",
      thinking: "1: W 6 8\n2: W 7 8 2 1\n3: W 9 8\nfree: *ask 13 -1",
      done: "J 1 4 2 4, J 13 4 2 4, W 1 4 2 1, W 13 4 2 1, *heart 5 7",
      alert: "K 7 5 2 1\nfree a: J 12 1, J 14 3, j 13 5\nfree b: J 13 2, J 15 5, j 12 7",
      file: "*sheet 5 7, W 4 9, W 10 9",
      sleep: "a 2 7 12 8, Q 2 7 12 1, Q 4 9 2 2, Q 9 9 2 2, Q 6 12 2 2, Q 11 12 2 2\nfree rise: *z 12 -1",
    },
  },
  reindeer: {
    body: `@2,3
...EEEEEE...
..EEEEEEEE..
EEEEEEEEEEEE
.BEEEEEEEEB.
..EEEEEEEE..
..EEEEEEEE..
..ECCCCCCE..
..CCCCCCCC..
..CCCCCCCC..
...CCCCCC...
....RRRR....
.....YY.....`,
    eyes: two(5, 5),
    always: ANTLERS,
    layers: {
      idle: "b 7 9 2 2",
      music: "b 7 9 2 2\na: Y 1 3 2 1, Y 13 2 2 1, Y 2 4\nb: Y 0 2 2 1, Y 14 3 2 1, Y 13 4",
      thinking: "b 7 9 2 2\n1: R 1 0, N 14 0\n2: Y 3 0, U 12 0\n3: U 2 2, R 13 2",
      done: "R 6 8 4 3\nfree blink: *star 5 -1",
      alert: "E 2 3 2 2, E 12 3 2 2\nblink: R 6 8 4 3",
      file: "b 7 9 2 2, *sheet 5 10",
      sleep: "b 7 9 2 2\nfree: W 0 14 16 2, W 2 13 4 1\nfree rise: *z 6 -2",
    },
  },
  pixel: {
    body: `@2,1
..X......X..
...X....X...
..XXXXXXXX..
.XXXXXXXXXX.
XXXXXXXXXXXX
XXXXXXXXXXXX
XXXXXXXXXXXX
XXXXXXXXXXXX
XXXXXXXXXXXx
.XXXXXXXXXx.
..xxxxxxxx..`,
    eyes: two(5, 5),
    always: "a: x 4 12 2 2, x 10 12 2 2\nb: x 5 12 2 1, x 9 12 2 1, x 3 12 1 2, x 12 12 1 2",
    move: { idle: "", sleep: "dim" },
    layers: {
      idle: "K 6 9 4 1, W 7 9",
      music: "K 6 9 4 2, R 7 10 2 1\nfree a: *note 0 0\nfree b: *note 13 0",
      thinking: "K 7 9 2 1\n1: W 3 4 10 1\n2: W 2 7 12 1\n3: W 2 9 12 1",
      done: "K 6 9 4 2, W 6 9 4 1\nfree a: Y 0 3, N 15 4, U 0 12, P 15 12\nfree b: P 1 1, Y 14 1, N 0 9, U 15 9",
      alert: "K 6 9 4 1\nblink: R 4 1, R 11 1, R 4 3 8 1, R 2 8 2 1, R 12 8 2 1\nfree blink: *bang 7 -3",
      file: "K 7 9 2 1, X 1 3 1 3, X 14 3 1 3\nfree: W 1 -1 14 3, A 3 0 10 1",
      sleep: "free rise: *z 12 -1",
    },
  },
  spark: {
    body: `@0,0
.......MM.......
.......MM.......
......MMMM......
......MMMM......
.....MMMMMM.....
...MMMMMMMMMM...
..MMMMMMMMMMMM..
MMMMMMMMMMMMMMMM
mMMMMMMMMMMMMMMm
..mMMMMMMMMMMm..
...mmMMMMMMmm...
.....mMMMMm.....
......mMMm......
......mMMm......
.......mm.......
.......mm.......`,
    eyes: two(5, 7),
    move: { music: "", sleep: "dim" },
    layers: {
      idle: "free blink: W 3 3, W 12 12",
      music: "free a: M 2 2 2 2, M 12 2 2 2, M 2 12 2 2, M 12 12 2 2\nfree b: M 3 3 2 2, M 11 3 2 2, M 3 11 2 2, M 11 11 2 2",
      thinking: "free 1: W 12 2 2 2\nfree 2: W 13 12 2 2\nfree 3: W 1 12 2 2",
      done: "K 7 10 2 1\nfree a: *spark 0 1, *spark 12 11\nfree b: *spark 13 1, *spark 1 11",
      alert: "K 7 10 2 2\nfree blink: Y 3 0, Y 2 1 2 1, Y 1 2 2 1, Y 2 3, Y 1 4, Y 13 11, Y 12 12 2 1, Y 13 13 2 1, Y 13 14, Y 12 15",
      file: "*sheet 5 10",
      sleep: "free rise: *z 12 0",
    },
  },
  sloth: {
    body: `@2,5
..ZZZZZZZZ..
.ZZZZZZZZZZ.
ZZCCCCCCCCZZ
ZzzzCCCCzzzZ
ZzzzCCCCzzzZ
ZzCCCKKCCCzZ
ZZCbCCCCbCZZ
.ZZCbbbbCZz.
..zzzzzzzz..`,
    eyes: two(4, 8),
    always: "free: B 0 2 16 1, b 0 3 16 1, N 14 1 2 1, N 0 1 1 1",
    move: { idle: "sway", music: "sway", done: "sway", sleep: "" },
    layers: {
      idle: ARMS,
      music: `${ARMS}\nfree a: N 6 1 2 1\nfree b: N 8 1 2 1\nfree rise: *note 6 -2`,
      thinking: `${ARMS}\na: N 8 11 4 1, n 11 12\nb: N 8 11 2 1`,
      done: "Z 3 1 2 6, C 3 0 2 1\na: Z 13 6 2 3, C 13 5 2 1\nb: Z 14 7 2 2, C 14 6 2 1",
      alert: `${ARMS}\nfree 3: *bang 7 -2`,
      file: `${ARMS}, *sheet 5 10`,
      sleep: `${ARMS}\nfree rise: *z 6 -2`,
    },
  },
  astronaut: {
    body: `@2,0
...LWWWWL...
..WWWWWWWW..
.WWeeeeeeWW.
WWeeeeeeeeWL
WeeeeeeeeeeL
WeeeeeeeeeeL
WeeeeeeeeeeL
WWeeeeeeeeLL
.WWeeeeeeLL.
..LLLLLLLL..
.WWWWWWWWLL.
.W.WRWWAL.L.
.L.WWWWWL.D.
...WL..WL...
...DD..DD...`,
    eyes: two(5, 4, { color: "W", shine: undefined }),
    move: { idle: "float", music: "float", thinking: "float", file: "float", sleep: "float" },
    layers: {
      idle: "A 4 3 2 1",
      music: "a: P 5 2, Y 8 2, N 11 3, U 6 8, P 9 8\nb: U 4 3, N 7 2, P 10 2, Y 5 7, N 10 7",
      thinking: "free 1: *spark 0 -1\nfree 2: *spark 13 1\nfree 3: *spark 13 12",
      done: "free: G 15 2 1 13\nfree a: R 11 -1 4 3\nfree b: R 11 0 4 3",
      alert: "blink: R 5 2 6 1, R 4 3 8 1, R 5 8 6 1, R 6 11\nK 7 7 2 1",
      file: "free: L 11 11 1 1\nfree bob: *sheet 11 9",
      sleep: "k 5 2 6 1, k 4 3 8 1, Y 10 3, Y 11 4\nfree blink: L 0 2, L 15 6, L 1 13\nfree rise: *z 13 -1",
    },
  },
  sprout: {
    body: `@3,9
cccccccccc
cccccccccd
.cccccccd.
.cccccccd.
.cccccccd.
..dddddd..`,
    eyes: two(5, 11, {}),
    move: { idle: "", music: "" },
    layers: {
      idle: `${STEM}\nsway: ${LEAVES}`,
      music: `${STEM}\na: N 1 0 3 2, N 3 2 3 1, N 5 3 2 1, N 10 3 5 2, N 9 4 2 1\nb: N 1 3 5 2, N 5 4 2 1, N 12 0 3 2, N 10 2 3 1, N 9 3 2 1`,
      thinking: `${STEM}, ${LEAVES}\n1: Y 7 3 2 1\n2: Y 7 2 2 1\n3: Y 6 1 4 1, Y 7 0 2 1`,
      done: `${STEM}, N 2 5 4 2, N 10 5 4 2, P 6 -1 4 2, P 4 1 2 3, P 10 1 2 3, P 6 3 4 2, Y 6 1 4 2`,
      alert: "n 7 5 2 4, y 3 6 4 1, y 2 7 2 2, y 9 6 4 1, y 12 7 2 2\nfree a: U 14 1 1 2\nfree b: U 14 3 1 2",
      file: `${STEM}, ${LEAVES}\nfree bob: *sheet 10 -1`,
      sleep: `${STEM}, n 5 1 2 4, n 9 1 2 4, N 6 0 1 4, N 9 0 1 4\nfree rise: *z 12 2`,
    },
  },
  swarm: {
    move: { done: "" , music: "" },
    layers: {
      idle: "a: M 7 1 2 2, M 12 3 2 2, M 14 8 2 2, M 11 12 2 2, m 6 13 2 2, m 1 11 2 2, m 0 6 2 2, m 3 2 2 2\nb: M 10 1 2 2, M 14 5 2 2, M 13 10 2 2, M 9 13 2 2, m 3 12 2 2, m 0 9 2 2, m 1 4 2 2, m 5 1 2 2",
      music: "a: M 1 12 2 2, M 1 9 2 2, M 5 12 2 2, M 5 9 2 2, M 5 6 2 2, M 5 3 2 2, M 9 12 2 2, M 9 9 2 2, M 13 12 2 2, M 13 9 2 2, M 13 6 2 2\nb: M 1 12 2 2, M 1 9 2 2, M 1 6 2 2, M 5 12 2 2, M 5 9 2 2, M 9 12 2 2, M 9 9 2 2, M 9 6 2 2, M 9 3 2 2, M 13 12 2 2",
      thinking: "M 7 7 2 2\n1: M 7 3 2 2, M 11 5 2 2\n2: M 11 9 2 2, M 7 11 2 2\n3: M 3 9 2 2, M 3 5 2 2",
      done: "M 1 7 2 2, M 3 9 2 2, M 5 11 2 2, M 7 9 2 2, M 9 7 2 2, M 11 5 2 2, M 13 3 2 2\nfree blink: W 1 2, W 14 12, W 10 13",
      alert: "blink: M 7 1 2 2, M 7 4 2 2, M 7 7 2 2, M 7 12 2 2\nfree a: M 2 3 2 2, M 12 10 2 2\nfree b: M 1 10 2 2, M 13 4 2 2",
      file: "M 3 1 2 2, M 6 1 2 2, M 9 1 2 2, M 11 4 2 2, M 11 7 2 2, M 11 10 2 2, M 3 4 2 2, M 3 7 2 2, M 3 10 2 2, M 3 13 2 2, M 7 13 2 2, M 11 13 2 2, W 6 5 3 1, W 6 8 3 1, W 6 11 3 1",
      sleep: "M 1 13 2 2, M 4 13 2 2, M 7 13 2 2, M 10 13 2 2, M 13 13 2 2, M 5 10 2 2, M 9 10 2 2\nfree rise: *z 7 3",
    },
  },
  kaomoji: {
    always: PARENS,
    eyes: one(5, 5, { color: "_" }),
    layers: {
      idle: MOUTH,
      music: `${MOUTH}\nfree a: *note 0 -2\nfree b: *note 12 -2`,
      thinking: "_ 6 9 4 1\nfree: *ask 13 -2",
      done: "_ 5 8 6 1, _ 6 9 4 2, P 4 8, P 11 8\nfree a: _ 0 2 1 2, _ 15 2 1 2\nfree b: _ 0 4 1 2, _ 15 4 1 2",
      alert: "_ 6 8 4 1, _ 6 9 1 3, _ 9 9 1 3, _ 6 12 4 1\nfree a: U 12 2 1 2\nfree b: U 12 3 1 2",
      file: `${MOUTH}\n*sheet 5 11`,
      sleep: "_ 7 9 2 1\nfree rise: *z 11 -1",
    },
  },
  hamster: {
    body: `@3,6
.OO....OO.
.OPOOOOPO.
.OOOOOOOO.
OOOOOOOOOO
OOOOOOOOOO
OCCCPPCCCO
.CCCCCCCC.`,
    eyes: one(5, 9),
    always: `free back: ${WHEEL}\nfree back a: S 7 1 2 14, S 1 7 14 2\nfree back b: S 3 3 2 2, S 5 5 2 2, S 9 5 2 2, S 11 3 2 2, S 3 11 2 2, S 11 11 2 2`,
    move: { idle: "bob", alert: "flip", sleep: "" },
    layers: {
      idle: "a: C 5 13 2 1, C 11 13 1 1\nb: C 4 13 1 1, C 9 13 2 1",
      music: "a: C 5 13 2 1, C 11 13 1 1\nb: C 4 13 1 1, C 9 13 2 1\nfree rise: *note 6 1",
      thinking: "C 5 13 2 1, C 9 13 2 1\na: T 7 12 2 2, b 7 12 1 2\nb: T 7 13 2 1",
      done: "C 5 13 2 1, C 9 13 2 1, O 2 8 1 2, O 13 8 1 2\nfree bob: *star 5 1",
      alert: "C 5 13 1 1, C 10 13 1 1\nfree blink: *bang 7 1",
      file: "*sheet 5 10",
      sleep: "C 5 13 6 1\nfree rise: *z 6 1",
    },
  },
  stickman: {
    layers: {
      idle: `${HEAD}, ${TRUNK}, ${STAND}, _ 5 5 1 4, _ 10 5 1 4`,
      music: `a: ${HEAD}, ${TRUNK}, _ 5 5 2 1, _ 4 2 1 3, _ 9 5 3 1, _ 11 6 1 3, _ 6 10 1 5, _ 9 10 3 1, _ 11 11 1 3\nb: ${HEAD}, ${TRUNK}, _ 9 5 2 1, _ 11 2 1 3, _ 4 5 3 1, _ 4 6 1 3, _ 9 10 1 5, _ 4 10 3 1, _ 4 11 1 3`,
      thinking: `${HEAD}, ${TRUNK}, ${STAND}, _ 5 5 2 1, _ 4 6 1 2, _ 5 8 2 1, _ 9 6 2 1, _ 10 4 1 2\nfree 1: L 12 2\nfree 2: L 13 1\nfree 3: *ask 13 -3`,
      done: `${HEAD}, ${TRUNK}, _ 5 10 2 1, _ 4 11 1 3, _ 9 10 2 1, _ 11 11 1 3, _ 5 4 2 1, _ 4 1 1 3, _ 9 4 2 1, _ 11 1 1 3\nfree blink: *spark 0 0, *spark 13 0`,
      alert: `a: ${HEAD}, ${TRUNK}, _ 4 5 3 1, _ 3 3 1 2, _ 9 5 3 1, _ 12 6 1 2, _ 5 10 2 1, _ 3 11 2 1, _ 9 10 2 1, _ 11 11 1 4\nb: ${HEAD}, ${TRUNK}, _ 4 5 3 1, _ 3 6 1 2, _ 9 5 3 1, _ 12 3 1 2, _ 5 10 1 1, _ 4 11 1 4, _ 9 10 2 1, _ 11 11 2 1\nfree blink: *bang 14 0`,
      file: `${HEAD}, ${TRUNK}, ${STAND}, _ 4 5 3 1, _ 9 5 1 1\n*sheet 9 5, _ 9 8`,
      sleep: "_ 0 11 4 4, _ 4 12 7 2, _ 11 12 5 1, _ 11 14 5 1, 0 1 13 2 1\nfree rise: *z 3 5",
    },
    move: { music: "", alert: "" },
  },
  koi: {
    body: `@1,4
.....WWWWW....
O..WWRRRWWWW..
OO.WRRRRWWWWW.
OOOWWRRWWWWWWW
OOOWWWWWWWRRWW
OO.LWWWWWRRRW.
O..LLWWWWWRL..
.....LLLLL....`,
    eyes: { left: 12, y: 6, size: 1, color: "K" },
    always: "O 7 3 3 1\na: O 0 5 1 2, O 7 12 3 1\nb: O 0 9 1 2, O 6 12 2 1, O 6 13",
    move: { idle: "sway", music: "bob", thinking: "sway", alert: "shake", sleep: "" },
    layers: {
      music: "free a: U 0 15 4 1, U 8 15 4 1, U 4 14 4 1, U 12 14 4 1\nfree b: U 4 15 4 1, U 12 15 4 1, U 0 14 4 1, U 8 14 4 1\nfree rise: *note 11 -1",
      thinking: "free 1: U 14 4\nfree 2: U 13 1 2 2\nfree 3: U 9 -1 3 3, k 10 0",
      done: "free a: U 2 14 2 1, U 12 14 2 1, U 5 15 6 1\nfree b: U 0 12, U 15 12, U 3 13, U 12 13, U 4 15 8 1",
      alert: "free: *bang 13 -2\nfree a: L 0 1 5 1, L 2 14 4 1\nfree b: L 2 1 5 1, L 0 14 4 1",
      file: "free: W 11 9 5 4, A 12 10 3 1, A 12 12 2 1",
      sleep: "free: n 1 13 1 3, n 3 14 1 2, n 13 12 1 4, T 0 15 16 1\nfree rise: U 14 3, U 12 0 2 2",
    },
  },
  snail: {
    body: SHELL,
    eyes: { left: 11, right: 14, y: 5, size: 1, color: "W" },
    eyesIn: { done: null, alert: null, sleep: null },
    move: { music: "", sleep: "breathe" },
    layers: {
      idle: `back: ${SNAIL}\nb: i 1 14`,
      music: `back: ${SNAIL}\na: W 4 5 1 1, W 8 9 1 1, Y 5 7 2 2\nb: W 8 5 1 1, W 4 9 1 1, Y 5 7 2 2\nfree rise: *note 11 0`,
      thinking: `back: ${SNAIL}\nfree 1: L 10 2\nfree 2: L 12 1\nfree 3: L 14 2`,
      done: `back: ${SNAIL}\n*star 3 5, Y 11 4 1 3, Y 10 5 3 1, Y 14 4 1 3, Y 13 5 3 1\nfree blink: *spark 0 0, *spark 8 0`,
      alert: "back: i 9 12 4 3\na: W 12 12 1 2\nb: W 13 12 1 1\nfree blink: *bang 13 4",
      file: `back: ${SNAIL}\nT 2 0 7 4, R 5 0 1 4, R 2 1 7 1`,
      sleep: "back: i 9 12 2 2\nfree rise: *z 11 2",
    },
  },
  lava: {
    body: `@3,0
...GGGG...
...SSSS...
..SSSSSS..
..SSSSSS..
..SSSSSS..
.SSSSSSSS.
.SSSSSSSS.
.SSSSSSSS.
.SSSSSSSS.
SSSSSSSSSS
SSSSSSSSSS
GGGGGGGGGG
DDDDDDDDDD
.DDDDDDDD.
DDDDDDDDDD`,
    eyes: one(6, 8),
    eyesIn: { music: null, done: null, file: null },
    move: { music: "", done: "", sleep: "" },
    layers: {
      idle: "under: M 5 7 6 4, M 4 9 8 2\na: M 7 3 2 2, M 9 5\nb: M 6 4 2 2, M 9 2",
      music: "a: M 4 9 2 2, M 7 4 2 7, M 10 7 2 4\nb: M 4 6 2 5, M 7 8 2 3, M 10 5 1 6, M 11 6 1 5",
      thinking: "under: M 5 7 6 4, M 4 9 8 2\n1: M 7 5 2 1\n2: M 7 3 2 2\n3: M 7 1 2 1",
      done: "bob: M 5 4 2 1, M 9 4 2 1, M 5 5 6 2, M 6 7 4 1, M 7 8 2 1\nM 4 10 8 1",
      alert: "under: R 5 7 6 4, R 4 9 8 2\na: R 6 2 2 2, R 8 5 2 1\nb: R 8 2 2 2, R 6 5 2 1\nfree blink: *bang 14 1",
      file: "M 4 10 8 1\nbob: M 6 3 4 6, W 7 4 2 1, W 7 6 2 1",
      sleep: "under: M 4 7 8 4\nfree rise: *z 12 0",
    },
  },
  lens: {
    body: `@1,1
....DDDDDD....
..DDSSSSSSDD..
.DSSkkkkkkSSD.
.DSkkkkkkkkSD.
DSkkkkkkkkkkSD
DSkkkkkkkkkkSD
DSkkkkkkkkkkSD
DSkkkkkkkkkkSD
DSkkkkkkkkkkSD
DSkkkkkkkkkkSD
.DSkkkkkkkkSD.
.DSSkkkkkkSSD.
..DDSSSSSSDD..
....DDDDDD....`,
    eyes: { left: 5, y: 5, size: 6, color: "M", shine: "W" },
    eyesIn: { sleep: null, done: null },
    move: { music: "", done: "", alert: "" },
    layers: {
      music: "a: M 5 2 6 1, M 5 13 6 1, M 2 5 1 6, M 13 5 1 6\nb: M 3 3 2 2, M 11 3 2 2, M 3 11 2 2, M 11 11 2 2",
      thinking: "a: G 7 3 1 2, G 11 7 2 1, G 8 11 1 2, G 3 8 2 1\nb: G 4 4 2 1, G 11 4 1 2, G 10 11 2 1, G 4 10 1 2",
      done: "N 5 5 6 6, W 6 6 2 2\nblink: W 7 0 2 16, W 0 7 16 2, W 4 4 8 8",
      alert: "free blink: R 13 0 3 3",
      file: "free: W 3 10 10 6, u 4 11 8 4, N 4 14 8 1, Y 10 12",
      sleep: "S 5 3 6 1, S 4 4 8 1, S 3 5 10 6, S 4 11 8 1, S 5 12 6 1, G 6 7 4 1, G 6 9 4 1\nfree rise: *z 12 -1",
    },
  },
  coffee: {
    body: `@1,6
WWWWWWWWWWW...
WbbbbbbbbbWWW.
WWWWWWWWWWL.WW
WWWWWWWWWWL..W
WWWWWWWWWWL..W
WWWWWWWWWWL.WW
WWWWWWWWWWLWW.
.WWWWWWWWL....
..LLLLLLL.....`,
    eyes: { left: 3, right: 7, y: 9, size: 2, color: "K", shine: "W" },
    always: "G 0 15 13 1",
    move: { music: "bob" },
    layers: {
      idle: "K 5 12 2 1\nfree a: L 3 3 1 2, L 4 1 1 2, L 8 3 1 2, L 9 1 1 2\nfree b: L 4 3 1 2, L 3 1 1 2, L 9 3 1 2, L 8 1 1 2",
      music: "K 5 12 2 1\nfree rise: *note 2 0, *note 7 1",
      thinking: "K 6 12\nfree a: G 3 1 1 6\nfree b: G 8 1 1 6",
      done: "K 4 12 4 1\nfree rise: *heart 3 1",
      alert: "K 5 12 2 2\na: b 1 7 1 4, b 11 7 1 3, b 6 5 2 1\nb: b 1 7 1 6, b 11 7 1 5, b 3 5 2 1",
      file: "K 5 12 2 1\nfree bob: *sheet 3 0",
      sleep: "e 2 7 9 1\nfree rise: *z 10 0",
    },
  },
  cradle: {
    body: undefined,
    always: `free: ${FRAME}`,
    move: { music: "", done: "", sleep: "" },
    layers: {
      idle: `${[5, 7, 9].map((x) => ball("L", x)).join(", ")}\na: S 2 2 1 6, L 0 8 2 2, ${ball("L", 11)}\nb: ${ball("L", 3)}, S 13 2 1 6, L 14 8 2 2`,
      music: `${ball("M", 7)}\na: S 2 2 1 6, M 0 8 2 2, S 4 2 1 7, M 3 9 2 2, ${ball("M", 9)}, ${ball("M", 11)}\nb: ${ball("M", 3)}, ${ball("M", 5)}, S 11 2 1 7, M 11 9 2 2, S 13 2 1 6, M 14 8 2 2`,
      thinking: `${[3, 5, 7, 9, 11].map((x) => ball("G", x)).join(", ")}\n1: U 3 10 2 2, U 11 10 2 2\n2: U 5 10 2 2, U 9 10 2 2\n3: U 7 10 2 2`,
      done: `S 3 2 1 5, N 3 7 2 2, S 5 2 1 7, N 5 9 2 2, S 7 2 1 9, N 7 11 2 2, S 9 2 1 7, N 9 9 2 2, S 11 2 1 5, N 11 7 2 2\nfree blink: *spark 2 11, *spark 11 11`,
      alert: `a: S 2 2 1 8, R 2 10 2 2, S 6 2 1 6, R 5 8 2 2, S 8 2 1 9, R 8 11 2 2, S 11 2 1 5, R 11 7 2 2\nb: S 4 2 1 5, R 4 7 2 2, S 6 2 1 9, R 6 11 2 2, S 10 2 1 6, R 9 8 2 2, S 12 2 1 8, R 12 10 2 2`,
      file: `${[3, 5, 7, 9, 11].map((x) => ball("L", x)).join(", ")}\n*sheet 5 3`,
      sleep: `${[3, 5, 7, 9, 11].map((x) => ball("G", x)).join(", ")}\nfree rise: *z 6 -3`,
    },
  },
  pulse: {
    move: { music: "", done: "", alert: "" },
    layers: {
      idle: "n 0 8 5 1, n 5 7, n 6 4 1 3, n 7 2 1 5, n 8 7 1 6, n 9 9 1 3, n 10 8 6 1\n1: N 0 8 5 1, N 5 7\n2: N 6 4 1 3, N 7 2 1 5, N 8 7 1 6, N 9 9 1 3\n3: N 10 8 6 1, W 15 8",
      music: "a: M 0 7 1 3, M 2 4 1 9, M 4 6 1 5, M 6 2 1 13, M 8 5 1 7, M 10 3 1 11, M 12 6 1 5, M 14 7 1 3\nb: M 0 5 1 7, M 2 7 1 3, M 4 3 1 11, M 6 6 1 5, M 8 2 1 13, M 10 6 1 5, M 12 4 1 9, M 14 6 1 5",
      thinking: "a: M 0 8, M 1 6 1 2, M 2 5 2 1, M 4 6 1 2, M 5 8, M 6 9 1 2, M 7 11 2 1, M 9 9 1 2, M 10 8, M 11 6 1 2, M 12 5 2 1, M 14 6 1 2, M 15 8\nb: M 0 8, M 1 9 1 2, M 2 11 2 1, M 4 9 1 2, M 5 8, M 6 6 1 2, M 7 5 2 1, M 9 6 1 2, M 10 8, M 11 9 1 2, M 12 11 2 1, M 14 9 1 2, M 15 8",
      done: "N 0 8 4 1, N 4 9, N 5 10, N 6 11 1 2, N 7 10 1 2, N 8 8 1 2, N 9 6 1 2, N 10 4 1 2, N 11 3\nfree blink: *spark 12 0",
      alert: "a: R 0 8 2 1, R 2 3 1 5, R 3 3 1 10, R 4 8 1 5, R 5 8 2 1, R 7 1 1 7, R 8 1 1 13, R 9 8 1 6, R 10 8 2 1, R 12 4 1 4, R 13 4 1 8, R 14 8 2 1\nb: R 0 8 1 1, R 1 5 1 3, R 2 5 1 8, R 3 8 3 1, R 6 2 1 6, R 7 2 1 11, R 8 8 1 5, R 9 8 2 1, R 11 1 1 7, R 12 1 1 12, R 13 8 3 1",
      file: "N 0 8 3 1, N 3 3 1 11, N 3 3 7 1, N 10 4, N 11 5, N 12 6 1 8, N 3 13 10 1, N 13 8 3 1, W 5 7 5 1, W 5 10 5 1",
      sleep: "D 0 11 16 1\n1: G 3 11 2 1\n2: G 7 11 2 1\n3: G 11 11 2 1\nfree rise: *z 6 3",
    },
  },
};
