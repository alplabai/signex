//! The columns of the BOM Studio table and the column chooser (#113).

/// The chooser's groups. Compare mode (a later unit) draws `PerSupplier`
/// right after `Part`; the chooser lists them in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StudioColumnGroup {
    Part,
    Sourcing,
    PerSupplier,
    Status,
}

impl StudioColumnGroup {
    pub const ALL: [Self; 4] = [Self::Part, Self::Sourcing, Self::PerSupplier, Self::Status];

    pub fn label(self) -> &'static str {
        match self {
            Self::Part => "Part",
            Self::Sourcing => "Sourcing",
            Self::PerSupplier => "Per-supplier",
            Self::Status => "Status",
        }
    }
}

/// A column that stays put while the table scrolls sideways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pin {
    Left,
    Right,
}

/// One column. `PerSupplier` is one supplier's whole group (stock, price at
/// the build quantity, supplier PN); its data arrives with compare mode.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StudioColumn {
    Index,
    Value,
    Designators,
    Qty,
    Footprint,
    Mpn,
    Manufacturer,
    Description,
    Supplier,
    SupplierPn,
    UnitPrice,
    LineTotal,
    Stock,
    BuyQty,
    PriceAge,
    PerSupplier(String),
    Status,
}

impl StudioColumn {
    /// Every column in chooser order: the sixteen fixed ones, then one per
    /// supplier in `suppliers`, then Status. The mockup's three suppliers
    /// make the 19 of the chooser.
    pub fn catalog<S: AsRef<str>>(suppliers: &[S]) -> Vec<Self> {
        let mut columns = vec![
            Self::Index,
            Self::Value,
            Self::Designators,
            Self::Qty,
            Self::Footprint,
            Self::Mpn,
            Self::Manufacturer,
            Self::Description,
            Self::Supplier,
            Self::SupplierPn,
            Self::UnitPrice,
            Self::LineTotal,
            Self::Stock,
            Self::BuyQty,
            Self::PriceAge,
        ];
        columns.extend(
            suppliers
                .iter()
                .map(|name| Self::PerSupplier(name.as_ref().to_string())),
        );
        columns.push(Self::Status);
        columns
    }

    /// The columns on in Chosen supplier mode, in chooser order.
    pub fn default_chosen<S: AsRef<str>>(suppliers: &[S]) -> Vec<Self> {
        Self::catalog(suppliers)
            .into_iter()
            .filter(Self::is_default_chosen)
            .collect()
    }

    pub fn is_default_chosen(&self) -> bool {
        !matches!(
            self,
            Self::Description | Self::BuyQty | Self::PriceAge | Self::PerSupplier(_)
        )
    }

    /// The columns on in Compare suppliers mode (mockup BCOL0): the part's
    /// number, value and quantity, the chosen supplier and its line total,
    /// every supplier's group and Status.
    pub fn default_compare<S: AsRef<str>>(suppliers: &[S]) -> Vec<Self> {
        Self::catalog(suppliers)
            .into_iter()
            .filter(Self::is_default_compare)
            .collect()
    }

    pub fn is_default_compare(&self) -> bool {
        matches!(
            self,
            Self::Index
                | Self::Value
                | Self::Qty
                | Self::Supplier
                | Self::LineTotal
                | Self::PerSupplier(_)
                | Self::Status
        )
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Index => "#",
            Self::Value => "Value",
            Self::Designators => "Designators",
            Self::Qty => "Qty",
            Self::Footprint => "Footprint",
            Self::Mpn => "MPN",
            Self::Manufacturer => "Manufacturer",
            Self::Description => "Description",
            Self::Supplier => "Supplier",
            Self::SupplierPn => "Supplier PN",
            Self::UnitPrice => "Unit price",
            Self::LineTotal => "Line total",
            Self::Stock => "Stock",
            Self::BuyQty => "Buy qty",
            Self::PriceAge => "Price age",
            Self::PerSupplier(name) => name,
            Self::Status => "Status",
        }
    }

    pub fn group(&self) -> StudioColumnGroup {
        match self {
            Self::Index
            | Self::Value
            | Self::Designators
            | Self::Qty
            | Self::Footprint
            | Self::Mpn
            | Self::Manufacturer
            | Self::Description => StudioColumnGroup::Part,
            Self::Supplier
            | Self::SupplierPn
            | Self::UnitPrice
            | Self::LineTotal
            | Self::Stock
            | Self::BuyQty
            | Self::PriceAge => StudioColumnGroup::Sourcing,
            Self::PerSupplier(_) => StudioColumnGroup::PerSupplier,
            Self::Status => StudioColumnGroup::Status,
        }
    }

    /// `#` and Value pin left, Status pins right.
    pub fn pin(&self) -> Option<Pin> {
        match self {
            Self::Index | Self::Value => Some(Pin::Left),
            Self::Status => Some(Pin::Right),
            _ => None,
        }
    }

    /// Numbers read right-aligned.
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            Self::Index
                | Self::Qty
                | Self::UnitPrice
                | Self::LineTotal
                | Self::Stock
                | Self::BuyQty
                | Self::PriceAge
        )
    }
}
