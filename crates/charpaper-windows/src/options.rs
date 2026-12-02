// How a window attaches behind the desktop icons.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachStrategy {
    #[default]
    Auto,
    ClassicWorkerW,
    RaisedDesktopChild,
    ProgmanDirect,
}

#[derive(Default, Clone, Debug)]
pub struct Options {
    pub strategy: AttachStrategy,
    pub not_layered: bool,
    pub no_spawn_workerw: bool,
    pub tree: bool,
}
