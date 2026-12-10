//! The AC'97 variant: the four codec registers the shipped driver writes when the sub-device ID is not the Revolution one.

use crate::defs::{mt_ac97_command, mt_ac97_data, mt_ac97_index};
use crate::{Chip, Error, Regs, Space};

/// The shipped driver polls 65536 times around each cycle.
const POLLS: u32 = 65_536;
/// Register and value pairs, in order (`mad_create_subsys`): 0x18 PCM out volume, 0x1a record select, 0x0e microphone volume, 0x1c record gain.
/// The values' meaning is the codec's, which is unknown here.
const INIT: [(u8, u16); 4] = [(0x18, 0x0808), (0x1a, 0), (0x0e, 0x8040), (0x1c, 0)];

impl<R: Regs> Chip<R> {
    fn ac97_wait(&mut self, mask: u32, want: u32) -> Result<(), Error> {
        for _ in 0..POLLS {
            if self.mt8(mt_ac97_command::OFFSET) as u32 & mask == want {
                return Ok(());
            }
            self.regs.stall_us(1);
        }
        Err(Error::Ac97Timeout)
    }

    /// One codec register write: wait for no cycle in progress and a ready codec, load the index and data, start the cycle and wait
    /// for it to end.
    fn ac97_write(&mut self, reg: u8, v: u16) -> Result<(), Error> {
        let (busy, ready, write) = (
            mt_ac97_command::write_cycle::MASK << mt_ac97_command::write_cycle::SHIFT
                | mt_ac97_command::read_cycle::MASK << mt_ac97_command::read_cycle::SHIFT,
            mt_ac97_command::codec_ready::MASK << mt_ac97_command::codec_ready::SHIFT,
            mt_ac97_command::write_cycle::MASK << mt_ac97_command::write_cycle::SHIFT,
        );
        self.ac97_wait(busy, 0)?;
        self.ac97_wait(ready, ready)?;
        self.put_mt8(mt_ac97_index::OFFSET, reg);
        self.regs.write(Space::Mt, mt_ac97_data::OFFSET as u32, 2, v as u32);
        self.put_mt8(mt_ac97_command::OFFSET, write as u8);
        self.ac97_wait(write, 0)
    }

    pub(crate) fn init_ac97(&mut self) -> Result<(), Error> {
        for (reg, v) in INIT {
            self.ac97_write(reg, v)?;
        }
        Ok(())
    }
}
