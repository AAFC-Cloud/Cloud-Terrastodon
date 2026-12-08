use crate::RegistrationSite;
use crate::Thing;
use crate::describe_shape;
use crate::known_thing_for_shape;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use linkme::distributed_slice;
use std::any::Any;

/// A typed contract contributed for an independently registered Thing.
pub struct ContractRegistration {
    subject: &'static Shape,
    payload: &'static (dyn Any + Sync),
    pub registration_site: RegistrationSite,
}

impl ContractRegistration {
    pub const fn of<T: Facet<'static>, C: Any + Sync>(
        payload: &'static C,
        registration_site: RegistrationSite,
    ) -> Self {
        Self {
            subject: T::SHAPE,
            payload,
            registration_site,
        }
    }

    /// Resolve the Thing and the requested typed payload after linking.
    pub fn get<C: Any + Sync>(&self) -> Result<Option<(&'static Thing, &'static C)>> {
        let payload: &'static dyn Any = self.payload;
        let Some(payload) = payload.downcast_ref::<C>() else {
            return Ok(None);
        };
        let thing = known_thing_for_shape(self.subject).ok_or_else(|| {
            let name = describe_shape(self.subject);
            eyre!(
                "{} registration at {} requires register_thing!({name})",
                std::any::type_name::<C>(),
                self.registration_site,
            )
        })?;
        Ok(Some((thing, payload)))
    }
}

#[distributed_slice]
pub static CONTRACT_REGISTRATION_POINTS: [ContractRegistration];

pub fn registered_contracts<C: Any + Sync>()
-> impl Iterator<Item = Result<(&'static Thing, &'static C)>> {
    CONTRACT_REGISTRATION_POINTS
        .iter()
        .filter_map(|entry| entry.get::<C>().transpose())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Facet)]
    struct UnregisteredSubject;

    #[test]
    fn a_contract_reports_its_missing_thing_and_registration_site() {
        static PAYLOAD: u32 = 1;
        let entry = ContractRegistration::of::<UnregisteredSubject, _>(
            &PAYLOAD,
            RegistrationSite::new("consumer.rs", 42),
        );
        let error = entry.get::<u32>().err().unwrap().to_string();
        assert!(error.contains("consumer.rs:42"), "{error}");
        assert!(
            error.contains("register_thing!(UnregisteredSubject)"),
            "{error}"
        );
    }
}
