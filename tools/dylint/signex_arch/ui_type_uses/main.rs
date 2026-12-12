// The shapes a text resolver gets wrong. `gui` stands for a GUI module,
// `hub` for a module that re-exports one of its types, `held` for a module
// whose types the gate scans. Every field reports the definition its type
// reaches, judged where the type is defined; every module reports the
// definitions its code names and the re-export modules it names them
// through.

pub mod gui {
    pub struct Color(pub u8);
    pub type Alias = Color;
    impl Color {
        pub fn value(&self) -> u8 {
            self.0
        }
    }
}

pub mod hub {
    pub use crate::gui::Color;
}

pub mod held {
    pub struct Thing {
        pub direct: crate::gui::Color,
        pub aliased: crate::gui::Alias,
        pub through_hub: crate::hub::Color,
        pub nested: Vec<Option<crate::gui::Color>>,
        pub erased: Box<dyn std::fmt::Debug + Send>,
        pub callback: fn(crate::gui::Color) -> u8,
    }

    pub enum Kind<T> {
        Plain(T),
        Named { x: crate::gui::Color },
    }

    macro_rules! make {
        ($name:ident) => {
            pub struct $name {
                pub c: crate::gui::Color,
            }
        };
    }
    make!(Made);

    pub fn calls(c: &crate::gui::Color) -> u8 {
        c.value()
    }

    pub mod inner {
        pub fn f() -> super::super::gui::Color {
            super::super::gui::Color(1)
        }
    }
}

fn main() {}
