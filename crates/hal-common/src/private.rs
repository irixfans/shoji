//! The HAL's private interface for display boards on XIO hosts (graphics-shared sections 4 and 12).
//! Every method defaults to "not provided", so the Indy, O2 and existing HALs stay as they are.

/// Class numbers a miniport passes to the private HAL query. Ours; cobalt's miniport queries 0x8100001.
pub const CLASS_XIO_LINK_RESET: u32 = 0x0810_1001;
pub const CLASS_XIO_DMA_ADDRESS: u32 = 0x0810_1002;
pub const CLASS_XIO_INTERRUPT: u32 = 0x0810_1003;
pub const CLASS_POST_DRIVER: u32 = 0x0810_1004;

/// The HAL does not provide this service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported;

/// An XIO widget and the node it hangs off. Open question S6: how a miniport learns these (bus data or registry).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widget {
    pub node: u16,
    pub number: u8,
}

/// A widget interrupt as `HalGetInterruptVector` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidgetInterrupt {
    pub vector: u32,
    pub irql: u8,
}

/// Words in InfiniteReality's boot template.
pub const TEMPLATE_WORDS: usize = 13;

/// What a head needs after a driver ran and the HAL draws again (the pad rule). Open question S6: copied
/// here or read from the STOP block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PostDriver {
    pub head_id: u32,
    pub pixel_mode: u32,
    pub template: [u32; TEMPLATE_WORDS],
}

/// The services a HAL implements for its hub (HEART, Hub, Bedrock).
pub trait Private {
    /// Resets the link to `w` ([`CLASS_XIO_LINK_RESET`]).
    fn link_reset(&mut self, _w: Widget) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
    /// The address `w` uses to reach physical `phys`, node bits included ([`CLASS_XIO_DMA_ADDRESS`]).
    fn widget_dma_address(&self, _w: Widget, _phys: u64) -> Result<u64, Unsupported> {
        Err(Unsupported)
    }
    /// Allocates an interrupt for `w` ([`CLASS_XIO_INTERRUPT`]).
    fn alloc_widget_interrupt(&mut self, _w: Widget) -> Result<WidgetInterrupt, Unsupported> {
        Err(Unsupported)
    }
    /// The record the head takes after a driver ran ([`CLASS_POST_DRIVER`]); `None` when it has none.
    fn post_driver(&self) -> Option<PostDriver> {
        None
    }
}

/// For a HAL with no XIO hub: every default.
pub struct NoXio;

impl Private for NoXio {}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Widget = Widget { node: 3, number: 0xc };

    #[test]
    fn a_hal_with_no_xio_hub_provides_nothing() {
        let mut h = NoXio;
        assert_eq!(h.link_reset(W), Err(Unsupported));
        assert_eq!(h.widget_dma_address(W, 0x1000), Err(Unsupported));
        assert_eq!(h.alloc_widget_interrupt(W), Err(Unsupported));
        assert_eq!(h.post_driver(), None);
    }

    #[test]
    fn a_hal_overrides_only_what_it_has() {
        struct One;
        impl Private for One {
            fn widget_dma_address(&self, w: Widget, phys: u64) -> Result<u64, Unsupported> {
                Ok(phys | (w.node as u64) << 40)
            }
        }
        let mut h = One;
        assert_eq!(h.widget_dma_address(W, 0x1000), Ok(3 << 40 | 0x1000));
        assert_eq!(h.link_reset(W), Err(Unsupported));
    }

    #[test]
    fn class_numbers_are_distinct_and_apart_from_cobalts() {
        let c = [CLASS_XIO_LINK_RESET, CLASS_XIO_DMA_ADDRESS, CLASS_XIO_INTERRUPT, CLASS_POST_DRIVER];
        for (i, a) in c.iter().enumerate() {
            assert_ne!(*a, 0x810_0001);
            assert!(c[i + 1..].iter().all(|b| a != b));
        }
    }
}
