//! The game's random number streams: 68 generators, each `state = mul·state ^ xor`, then the state's halves
//! swapped with the high half shifted arithmetically; the value is the state's low 31 bits. A start seeds every
//! stream from one master generator, itself seeded from a value the original takes from the clock (so any seed
//! is one the original could have drawn).

const MUL: [u32; 68] = [
    0x7D2B89DD, 0x65542E9B, 0x0EBB6BD7, 0x35256BA6, 0x509D2660, 0x5D2D3695, 0x5B147842, 0x1E80017C,
    0x67B5316A, 0x17BB3F01, 0x4C302A37, 0x01402228, 0x464279A5, 0x2FDB6F1D, 0x43642F54, 0x5F580F83,
    0x38C90CF4, 0xCA6DD8A7, 0xBE8E2B3E, 0x87FCB865, 0xEBCECF08, 0xDAB84AB0, 0x85D359D2, 0xDF31B81B,
    0xFFADD5BC, 0xF85288BF, 0x97551D91, 0x523BF81E, 0x35F042C4, 0xB7E893E2, 0x9C14CFB9, 0xB33C0C51,
    0x6293079A, 0x1779156F, 0xCED4B944, 0x6D883085, 0x3863428B, 0x4A65C695, 0x9B9F0A9D, 0x82546D1D,
    0xD75C27F8, 0x3BD78424, 0x5FD4DF1D, 0xDD1C81CF, 0x4C9A8652, 0x7708A851, 0xF9A41118, 0x70251ABA,
    0x1C62248C, 0x12536864, 0x4CEF37DA, 0x09AFA9E8, 0xF3418857, 0xBC4A5CF2, 0xB42A28BD, 0x58776FD1,
    0xA306320E, 0x53E6B0EE, 0x47E4CBEE, 0xA45DEE02, 0x2614B577, 0x22ABB5AF, 0x456A386D, 0xAA5EE91E,
    0x542AA806, 0xA451100A, 0xEF0398B0, 0x2A14C998,
];
const XOR: [u16; 68] = [
    0x2813, 0x5FF3, 0x2BA9, 0xDE78, 0xB475, 0xC2A2, 0x69C5, 0x04E9, 0xAC84, 0xDCF5, 0x7921, 0xB61A, 0xFB8D,
    0xB409, 0xE307, 0x3322, 0x4C28, 0xBA54, 0x52AB, 0x3F77, 0x023E, 0x48E2, 0xEC4F, 0xA44A, 0x9E54, 0x3551,
    0x1F71, 0x6319, 0x249D, 0xBF35, 0x5A75, 0x7FDF, 0x73A5, 0xABED, 0x40EF, 0x3AF2, 0xAAF7, 0xC892, 0x6F45,
    0x9918, 0x9C95, 0x807D, 0xA1B8, 0x04F3, 0x3C4C, 0x836D, 0x9145, 0xE319, 0x3F88, 0xE911, 0xD19F, 0x2D08,
    0x92D0, 0x47FB, 0xE9B3, 0xC131, 0x598A, 0x5E94, 0xF543, 0xDBB1, 0xD816, 0x2599, 0xE116, 0x1D9C, 0xDC95,
    0xC038, 0xA2C7, 0x8E6A,
];

/// FFX-2's streams: `state = 5·mul·state + add + 1`, then the halves swapped as FFX does.
#[rustfmt::skip]
const FFX2_MUL: [u32; 68] = [
    0x7D2B89DD, 0x65542E9B, 0x0EBB6BD7, 0x35256BA5, 0x509D2661, 0x5D2D3695, 0x5B147843, 0x1E80017D,
    0x67B53169, 0x17BB3F01, 0x4C302A37, 0x01402229, 0x464279A5, 0x2FDB6F1D, 0x43642F53, 0x5F580F83,
    0x38C90CF5, 0xCA6DD8A7, 0xBE8E2B3F, 0x87FCB865, 0xEBCECF07, 0xDAB84AB1, 0x85D359D1, 0xDF31B81B,
    0xFFADD5BD, 0xF85288BF, 0x97551D91, 0x523BF81E, 0x35F042C3, 0xB7E893E3, 0x9C14CFB9, 0xB33C0C51,
    0x62930799, 0x1779156F, 0xCED4B945, 0x6D883085, 0x3863428B, 0x4A65C695, 0x9B9F0A9D, 0x82546D1D,
    0xD75C27F7, 0x3BD78425, 0x5FD4DF1D, 0xDD1C81CF, 0x4C9A8651, 0x7708A851, 0xF9A41119, 0x70251AB9,
    0x1C62248D, 0x12536863, 0x4CEF37DB, 0x09AFA9E7, 0xF3418857, 0xBC4A5CF3, 0xB42A28BD, 0x58776FD1,
    0xA306320D, 0x53E6B0EF, 0x47E4CBED, 0xA45DEE01, 0x2614B577, 0x22ABB5AF, 0x456A386D, 0xAA5EE91F,
    0x542AA805, 0xA451100B, 0xEF0398BF, 0x2A14C999,
];
#[rustfmt::skip]
const FFX2_ADD: [u16; 68] = [
    0x2813, 0x5FF3, 0x2BA9, 0xDE77, 0xB475, 0xC2A1, 0x69C5, 0x04E9, 0xAC83, 0xDCF5, 0x7921, 0xB61B, 0xFB8D,
    0xB409, 0xE307, 0x3321, 0x4C29, 0xBA53, 0x52AB, 0x3F77, 0x023F, 0x48E1, 0xEC4F, 0xA449, 0x9E53, 0x3551,
    0x1F71, 0x6319, 0x249D, 0xBF35, 0x5A75, 0x7FDF, 0x73A5, 0xABED, 0x40EF, 0x3AF3, 0xAAF7, 0xC891, 0x6F45,
    0x9917, 0x9C95, 0x807D, 0xA1B9, 0x04F3, 0x3C4D, 0x836D, 0x9145, 0xE319, 0x3F87, 0xE911, 0xD19F, 0x2D09,
    0x92D1, 0x47FB, 0xE9B3, 0xC131, 0x5989, 0x5E95, 0xF543, 0xDBB1, 0xD817, 0x2599, 0xE115, 0x1D9D, 0xDC95,
    0xC037, 0xA2C7, 0x8E69,
];

/// All streams' states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RngStreams {
    /// FFX-2's generators.
    ffx2: bool,
    pub state: [u32; 68],
    /// The master generator after the seeding (DAT c42200, 7989a0), which a few draws still use.
    pub master: u32,
}

impl Default for RngStreams {
    fn default() -> Self {
        RngStreams::seeded(1, 0)
    }
}

impl RngStreams {
    /// The seeding at a save's start: the master generator from `clock` (the original's clock-byte value, 1–256)
    /// times `n + 1`, one value dropped, then one value per stream.
    pub fn seeded(clock: u32, n: u32) -> RngStreams {
        let seed = clock.wrapping_mul(n.wrapping_add(1));
        let mut master = seed.wrapping_mul(0x420C_56D7).wrapping_add(0x2E0A);
        let mut draw = || {
            let v = master.wrapping_mul(0x5D58_8B65).wrapping_add(0x3C35);
            master = (((v as i32) >> 16) as u32).wrapping_add(v << 16);
            master & 0x7FFF_FFFF
        };
        draw();
        let state = std::array::from_fn(|_| draw());
        RngStreams { ffx2: false, state, master }
    }

    /// FFX-2's seeding (61e1b0): the master's first value has other numbers, and none is dropped.
    pub fn seeded_ffx2(clock: u32, n: u32) -> RngStreams {
        let seed = clock.wrapping_mul(n.wrapping_add(1));
        let v = seed.wrapping_mul(0xB6EC_FFD3).wrapping_add(0x8E81_D427);
        let master = (((v as i32) >> 16) as u32).wrapping_add(v << 16);
        let mut s = RngStreams { ffx2: true, state: [0; 68], master };
        for i in 0..s.state.len() {
            s.state[i] = s.next_master();
        }
        s
    }

    /// A game's streams from the clock's value.
    pub fn seeded_for(game: aerugo_formats::Game, clock: u32) -> RngStreams {
        match game {
            aerugo_formats::Game::Ffx => RngStreams::seeded(clock, 0),
            aerugo_formats::Game::Ffx2 => RngStreams::seeded_ffx2(clock, 0),
        }
    }

    /// 7989a0: the master generator's next value.
    pub fn next_master(&mut self) -> u32 {
        let v = self.master.wrapping_mul(0x5D58_8B65).wrapping_add(0x3C35);
        self.master = (((v as i32) >> 16) as u32).wrapping_add(v << 16);
        self.master & 0x7FFF_FFFF
    }

    /// The next value of stream `i`.
    pub fn next(&mut self, i: usize) -> u32 {
        let s = if self.ffx2 {
            FFX2_MUL[i].wrapping_mul(self.state[i]).wrapping_mul(5).wrapping_add(u32::from(FFX2_ADD[i]) + 1)
        } else {
            MUL[i].wrapping_mul(self.state[i]) ^ u32::from(XOR[i])
        };
        let s = (((s as i32) >> 16) as u32).wrapping_add(s << 16);
        self.state[i] = s;
        s & 0x7FFF_FFFF
    }
}
