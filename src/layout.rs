// Written by layout.py from btm's core/src/play/layout_gen.rs (github.com/ozgb/btm): do not edit.
// btm is under the MIT License, Copyright (c) 2026 Oscar Bailey: see LICENSE-btm.
#![allow(non_snake_case, non_upper_case_globals)]

pub mod Cell {
    pub const unit: u32 = 0;
    pub const high: u32 = 5;
    pub const low: u32 = 6;
    pub const metal: u32 = 7;
    pub const feature: u32 = 8;
    pub const offsetY: u32 = 10;
    pub const offsetX: u32 = 11;
    pub const flags: u32 = 12;
    pub const SIZE: u32 = 13;
}

pub mod Feature {
    pub const energy: u32 = 236;
    pub const metal: u32 = 240;
    pub const flags16: u32 = 254;
    pub const SIZE: u32 = 256;
}

pub mod Game {
    pub const players: u32 = 7011;
    pub const width: u32 = 82483;
    pub const height: u32 = 82487;
    pub const featureCount: u32 = 82515;
    pub const windSpeedMin: u32 = 82523;
    pub const windSpeedMax: u32 = 82527;
    pub const tidal: u32 = 82535;
    pub const features: u32 = 82543;
    pub const seaLevel: u32 = 82559;
    pub const cells: u32 = 82567;
    pub const units: u32 = 82775;
    pub const unitsEnd: u32 = 82779;
    pub const unitDefCount: u32 = 82831;
    pub const defs: u32 = 82843;
    pub const windSpeedDenominator: u32 = 229064;
    pub const windStrength: u32 = 229086;
    pub const ticks: u32 = 232007;
    pub const net: u32 = 233961;
}

pub mod Mission {
    pub const missionName: u32 = 2580;
    pub const rules: u32 = 3508;
    pub const ruleCount: u32 = 3512;
}

pub mod MissionRule {
    pub const type_: u32 = 0;
    pub const x: u32 = 8;
    pub const z: u32 = 10;
    pub const SIZE: u32 = 12;
}

pub mod MovementClass {
    pub const SIZE: u32 = 16;
}

pub mod MovementClassTable {
    pub const SIZE: u32 = 512;
}

pub mod Order {
    pub const kind: u32 = 4;
    pub const state: u32 = 5;
    pub const target: u32 = 22;
    pub const pos: u32 = 34;
    pub const ticks: u32 = 54;
    pub const radius: u32 = 58;
    pub const progress: u32 = 62;
    pub const flags_42: u32 = 66;
    pub const next: u32 = 74;
}

pub mod PassMap {
    pub const footprintX: u32 = 0;
    pub const footprintZ: u32 = 2;
    pub const defined: u32 = 12;
    pub const width: u32 = 16;
    pub const height: u32 = 20;
    pub const cells: u32 = 24;
    pub const SIZE: u32 = 32;
}

pub mod Player {
    pub const active: u32 = 0;
    pub const unitsBegin: u32 = 103;
    pub const unitsEnd: u32 = 107;
    pub const type_: u32 = 115;
    pub const energy: u32 = 140;
    pub const energyIncome: u32 = 144;
    pub const energyUsage: u32 = 148;
    pub const metal: u32 = 152;
    pub const metalIncome: u32 = 156;
    pub const metalUsage: u32 = 160;
    pub const energyCapacity: u32 = 164;
    pub const metalCapacity: u32 = 168;
    pub const totalEnergyProduced: u32 = 172;
    pub const totalMetalProduced: u32 = 180;
    pub const energyWasted: u32 = 204;
    pub const metalWasted: u32 = 212;
    pub const kills: u32 = 252;
    pub const losses: u32 = 254;
    pub const allied: u32 = 264;
    pub const SIZE: u32 = 331;
}

pub mod SimGlobals {
    pub const g_movementClasses: u32 = 676;
    pub const g_passMaps: u32 = 48188;
}

pub mod Unit {
    pub const motion: u32 = 0;
    pub const weapons: u32 = 4;
    pub const extraction: u32 = 88;
    pub const list: u32 = 92;
    pub const pos: u32 = 106;
    pub const yWhole: u32 = 112;
    pub const def: u32 = 146;
    pub const unitDefIndex: u32 = 166;
    pub const healthPercent: u32 = 246;
    pub const playerIndex: u32 = 255;
    pub const buildLeft: u32 = 260;
    pub const health: u32 = 264;
    pub const activateFlags: u32 = 270;
    pub const flags: u32 = 272;
    pub const SIZE: u32 = 280;
}

pub mod UnitDef {
    pub const unitname: u32 = 32;
    pub const footprintx: u32 = 330;
    pub const footprintz: u32 = 332;
    pub const yardmap: u32 = 334;
    pub const count: u32 = 338;
    pub const ids: u32 = 342;
    pub const modelMaxY: u32 = 366;
    pub const energyCost: u32 = 390;
    pub const metalCost: u32 = 394;
    pub const maxvelocity: u32 = 402;
    pub const movementclass: u32 = 438;
    pub const maxwaterdepth: u32 = 446;
    pub const minwaterdepth: u32 = 448;
    pub const energymake: u32 = 450;
    pub const energyuse: u32 = 454;
    pub const extractsMetal: u32 = 462;
    pub const windgenerator: u32 = 466;
    pub const tidalgenerator: u32 = 470;
    pub const energystorage: u32 = 482;
    pub const metalstorage: u32 = 486;
    pub const buildtime: u32 = 490;
    pub const weapons: u32 = 494;
    pub const maxHealth: u32 = 506;
    pub const buildRate: u32 = 510;
    pub const range: u32 = 514;
    pub const radardistance: u32 = 516;
    pub const explodeas: u32 = 544;
    pub const maxslope: u32 = 552;
    pub const draft: u32 = 556;
    pub const makesMetal: u32 = 557;
    pub const mobile: u32 = 559;
    pub const flags1: u32 = 577;
    pub const flags2: u32 = 581;
    pub const SIZE: u32 = 585;
}

pub mod WeaponDef {
    pub const energyPerShot: u32 = 192;
    pub const metalPerShot: u32 = 196;
    pub const damage: u32 = 212;
    pub const areaOfEffect: u32 = 214;
    pub const range: u32 = 220;
    pub const reloadTime: u32 = 228;
    pub const burst: u32 = 234;
    pub const flags: u32 = 273;
}
