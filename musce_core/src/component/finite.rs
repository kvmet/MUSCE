use serde::{Serialize, Serializer, ser};

pub(super) fn to_value<T: Serialize>(value: &T) -> serde_json::Result<serde_json::Value> {
    value.serialize(Finite(serde_json::value::Serializer))
}

// serde_json turns nonfinite floats into null, indistinguishable from None.
struct Finite<T>(T);

impl<T: Serialize + ?Sized> Serialize for Finite<&T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(Finite(serializer))
    }
}

macro_rules! forward {
    ($method:ident($($name:ident: $ty:ty),*)) => {
        fn $method(self, $($name: $ty),*) -> Result<S::Ok, S::Error> {
            self.0.$method($($name),*)
        }
    };
}

macro_rules! compound {
    ($kind:ident, $method:ident($($name:ident: $ty:ty),*)) => {
        type $kind = Finite<S::$kind>;

        fn $method(self, $($name: $ty),*) -> Result<Self::$kind, S::Error> {
            self.0.$method($($name),*).map(Finite)
        }
    };
}

impl<S: Serializer> Serializer for Finite<S> {
    type Ok = S::Ok;
    type Error = S::Error;

    fn serialize_f32(self, value: f32) -> Result<S::Ok, S::Error> {
        if !value.is_finite() {
            return Err(ser::Error::custom("nonfinite float"));
        }
        self.0.serialize_f32(value)
    }

    fn serialize_f64(self, value: f64) -> Result<S::Ok, S::Error> {
        if !value.is_finite() {
            return Err(ser::Error::custom("nonfinite float"));
        }
        self.0.serialize_f64(value)
    }

    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<S::Ok, S::Error> {
        self.0.serialize_some(&Finite(value))
    }

    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<S::Ok, S::Error> {
        self.0.serialize_newtype_struct(name, &Finite(value))
    }

    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<S::Ok, S::Error> {
        self.0
            .serialize_newtype_variant(name, index, variant, &Finite(value))
    }

    forward!(serialize_bool(v: bool));
    forward!(serialize_i8(v: i8));
    forward!(serialize_i16(v: i16));
    forward!(serialize_i32(v: i32));
    forward!(serialize_i64(v: i64));
    forward!(serialize_i128(v: i128));
    forward!(serialize_u8(v: u8));
    forward!(serialize_u16(v: u16));
    forward!(serialize_u32(v: u32));
    forward!(serialize_u64(v: u64));
    forward!(serialize_u128(v: u128));
    forward!(serialize_char(v: char));
    forward!(serialize_str(v: &str));
    forward!(serialize_bytes(v: &[u8]));
    forward!(serialize_unit());
    forward!(serialize_none());
    forward!(serialize_unit_struct(name: &'static str));
    forward!(serialize_unit_variant(name: &'static str, index: u32, variant: &'static str));

    compound!(SerializeSeq, serialize_seq(len: Option<usize>));
    compound!(SerializeTuple, serialize_tuple(len: usize));
    compound!(
        SerializeTupleStruct,
        serialize_tuple_struct(name: &'static str, len: usize)
    );
    compound!(
        SerializeTupleVariant,
        serialize_tuple_variant(name: &'static str, index: u32, variant: &'static str, len: usize)
    );
    compound!(SerializeMap, serialize_map(len: Option<usize>));
    compound!(
        SerializeStruct,
        serialize_struct(name: &'static str, len: usize)
    );
    compound!(
        SerializeStructVariant,
        serialize_struct_variant(name: &'static str, index: u32, variant: &'static str, len: usize)
    );
}

macro_rules! children {
    ($kind:ident, $($method:ident($($key:ident: $ty:ty),*)),+) => {
        impl<S: ser::$kind> ser::$kind for Finite<S> {
            type Ok = S::Ok;
            type Error = S::Error;

            $(fn $method<T: Serialize + ?Sized>(&mut self, $($key: $ty,)* value: &T) -> Result<(), S::Error> {
                self.0.$method($($key,)* &Finite(value))
            })+

            fn end(self) -> Result<S::Ok, S::Error> {
                self.0.end()
            }
        }
    };
}

children!(SerializeSeq, serialize_element());
children!(SerializeTuple, serialize_element());
children!(SerializeTupleStruct, serialize_field());
children!(SerializeTupleVariant, serialize_field());
children!(SerializeMap, serialize_key(), serialize_value());
children!(SerializeStruct, serialize_field(key: &'static str));
children!(SerializeStructVariant, serialize_field(key: &'static str));
