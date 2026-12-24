use super::*;
use crate::schema::Comparison;

pub(super) fn validate_gauge_name(id: &GaugeId) -> Result<(), StateRegistrationError> {
    let name = id.as_str();
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(StateRegistrationError::InvalidGauge {
            gauge: name.to_string(),
            reason: "ids must be nonempty and contain no whitespace or control characters".into(),
        });
    }
    Ok(())
}

impl StateRegistry {
    pub(crate) fn require_measure(&self, id: &GaugeId) -> Result<(), EvaluationError> {
        match self.gauges.get(id).map(|entry| entry.kind) {
            None => Err(EvaluationError::UnknownGauge(id.clone())),
            Some(GaugeKind::Attribute) => Err(EvaluationError::UnorderedGauge(id.clone())),
            Some(GaugeKind::Measure) => Ok(()),
        }
    }

    pub(super) fn value_index(
        &self,
        gauge: &GaugeId,
        region: &GaugeRegionId,
    ) -> Result<usize, EvaluationError> {
        self.gauges
            .get(gauge)
            .ok_or_else(|| EvaluationError::UnknownGauge(gauge.clone()))?
            .values
            .get(region)
            .copied()
            .ok_or_else(|| EvaluationError::UnknownGaugeRegion {
                gauge: gauge.clone(),
                region: region.clone(),
            })
    }

    pub(crate) fn validate_gauge_test(
        &self,
        id: &GaugeId,
        test: &GaugeTest,
    ) -> Result<(), EvaluationError> {
        if !self.has_gauge(id) {
            return Err(EvaluationError::UnknownGauge(id.clone()));
        }
        match test {
            GaugeTest::Is(v) | GaugeTest::IsNot(v) => {
                self.value_index(id, v)?;
            }
            GaugeTest::AtLeast(v) | GaugeTest::AtMost(v) => {
                self.require_measure(id)?;
                self.value_index(id, v)?;
            }
            GaugeTest::IsSet
            | GaugeTest::IsUnset
            | GaugeTest::Compare(Comparison::Eq | Comparison::Ne, _) => {}
            GaugeTest::Compare(_, _) => self.require_measure(id)?,
        }
        Ok(())
    }

    pub(super) fn validate_gauge_formula(
        &self,
        formula: &Formula,
        schema: &AffordanceSchema,
        action: &Action,
        meter: &mut Meter,
    ) -> Result<(), Abort<EvaluationError>> {
        let invalid = |reason: String| Abort::Error(EvaluationError::InvalidFormula(reason));
        meter.charge_n(schema.parameters().len() as u64)?;
        meter.charge_n(formula.locals().len() as u64)?;
        for condition in formula.conditions() {
            meter.charge()?;
            if let Condition::Gauge { gauge, test, .. } = condition {
                self.validate_gauge_test(gauge, test)
                    .map_err(Abort::Error)?;
            }
        }
        self.validate_formula(formula, schema).map_err(invalid)?;
        crate::perform::validate_inputs(self, schema, action).map_err(|e| invalid(e.to_string()))
    }

    pub(super) fn test_gauge(
        &self,
        gauge: &GaugeId,
        test: &GaugeTest,
        left: Option<GaugeRegionId>,
        right: Option<GaugeRegionId>,
    ) -> Result<bool, EvaluationError> {
        let rank = |v| self.value_index(gauge, v);
        Ok(match test {
            GaugeTest::Is(v) => left.as_ref() == Some(v),
            GaugeTest::IsNot(v) => left.as_ref() != Some(v),
            GaugeTest::IsSet => left.is_some(),
            GaugeTest::IsUnset => left.is_none(),
            GaugeTest::AtLeast(v) => match left {
                Some(a) => rank(&a)? >= rank(v)?,
                None => false,
            },
            GaugeTest::AtMost(v) => match left {
                Some(a) => rank(&a)? <= rank(v)?,
                None => false,
            },
            GaugeTest::Compare(op, _) => {
                let (Some(a), Some(b)) = (left, right) else {
                    return Ok(false);
                };
                match op {
                    Comparison::Eq => a == b,
                    Comparison::Ne => a != b,
                    Comparison::Lt => rank(&a)? < rank(&b)?,
                    Comparison::Le => rank(&a)? <= rank(&b)?,
                    Comparison::Gt => rank(&a)? > rank(&b)?,
                    Comparison::Ge => rank(&a)? >= rank(&b)?,
                }
            }
        })
    }
}
