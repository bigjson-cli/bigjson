//! A made-up command line.
pub struct Options {
    #[arg(short, long, help = "p")]
    pub port: Option<u16>,

    #[arg(long, help = "r")]
    pub read_only: bool,

    #[arg(long = "lamp", value_name = "NAME", help = "l")]
    pub named: Option<String>,
}
