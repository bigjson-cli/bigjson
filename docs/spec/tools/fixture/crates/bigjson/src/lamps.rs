//! Made-up lamps.
const LAMP_FILE: &str = "lamp.jsonl";

pub fn request(lamps: &Lamps, name: &str) -> Result<(), Failure> {
    lamps.switch_on(name)
}

pub fn shelf(data: &Path) -> PathBuf {
    data.join("shelf")
}

pub struct Lamps;

struct Lamp {
    given: bool,
}

impl Lamps {
    pub fn switch_on(&self, name: &str) -> Result<(), Failure> {
        let lamp = self.find(name)?;
        lamp.write("on")
    }

    pub fn switch_off(&self, name: &str) -> Result<(), Failure> {
        self.find(name)?.write("off")
    }

    fn find(&self, name: &str) -> Result<Lamp, Failure> {
        self.all().get(name).ok_or_else(|| missing(name))
    }

    pub fn burn(&self) {
        self.mark("broken");
    }

    pub fn rename(&self, name: &str) {
        checked(name);
    }
}

pub fn checked(name: &str) -> bool {
    name.len() <= 8
}

#[cfg(test)]
mod tests {
    fn checked() {}
}
