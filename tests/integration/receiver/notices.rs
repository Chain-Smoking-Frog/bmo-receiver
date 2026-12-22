//! The acknowledgement of a setting (docs/voiced-notices.md, 「The rule」): its fact is the row's text, alone.

use bmo_receiver::receiver::notices::kind;
use receiver_codes::SettingFact;

#[test]
fn every_acknowledgement_of_one_setting_stands_under_one_kind() {
  assert_eq!(
    kind(&SettingFact::RestartNoticeSwitched { on: false }),
    kind(&SettingFact::RestartNoticeSwitched { on: true })
  );
  assert_eq!(kind(&SettingFact::MuteTargetMissing), "setting:mute");
  assert_ne!(kind(&SettingFact::PhotosSwitched { on: true }), kind(&SettingFact::ChatAllowed));
}
