//! One call for each route of the receiver's fixed API, behind its token (`docs/api.md`).

use reqwest::{Client, Method, RequestBuilder, StatusCode, Url};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::types::*;
use crate::wire::{Answer, ClientFailure, Page, WireError};

/// `request`, which carries no bearer yet, sent under `key` and once more under `token` where the receiver refuses the
/// key 401 or 403; under `token` alone where no key is held, under `key` alone where the token is empty.
pub async fn sent_under(
  request: RequestBuilder,
  key: Option<&str>,
  token: &str,
) -> reqwest::Result<reqwest::Response> {
  let Some(key) = key else {
    return request.bearer_auth(token).send().await;
  };
  let again = request.try_clone().filter(|_| !token.is_empty());
  let answer = request.bearer_auth(key).send().await?;

  match again {
    Some(again) if matches!(answer.status(), StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
      again.bearer_auth(token).send().await
    }
    _ => Ok(answer),
  }
}

/// The receiver at one base address, called with one bearer token, or a unit's key before it.
#[derive(Debug, Clone)]
pub struct ReceiverClient {
  http: Client,
  base: Url,
  token: String,
  key: Option<String>,
}

impl ReceiverClient {
  /// The receiver whose routes stand at `base`, called with `token`; `None` where the address does not read.
  pub fn new(base: &str, token: impl Into<String>) -> Result<Self, String> {
    let base = Url::parse(base).map_err(|why| format!("{base} is no address: {why}"))?;
    if base.cannot_be_a_base() {
      return Err(format!("{base} is no base address"));
    }

    Ok(Self {
      http: Client::new(),
      base,
      token: token.into(),
      key: None,
    })
  }

  /// The same receiver called under `key` first, as [`sent_under`] does.
  pub fn keyed(mut self, key: Option<String>) -> Self {
    self.key = key;
    self
  }

  /// The same receiver called through another HTTP client, such as one with a timeout of its own.
  pub fn with_http(mut self, http: Client) -> Self {
    self.http = http;
    self
  }

  fn url(&self, segments: &[&str]) -> Url {
    let mut url = self.base.clone();
    {
      let mut path = url.path_segments_mut().expect("the base address takes segments");
      path.pop_if_empty();
      path.extend(segments);
    }
    url
  }

  fn request(&self, method: Method, segments: &[&str]) -> RequestBuilder {
    self.http.request(method, self.url(segments))
  }

  async fn answered<T: DeserializeOwned>(&self, request: RequestBuilder) -> Answer<T> {
    let answer = self.sent(request).await?;
    let bytes = answer.bytes().await.map_err(|why| ClientFailure::Unreadable(why.to_string()))?;
    serde_json::from_slice(&bytes).map_err(|why| ClientFailure::Unreadable(why.to_string()))
  }

  async fn sent(&self, request: RequestBuilder) -> Answer<reqwest::Response> {
    let answer = sent_under(request, self.key.as_deref(), &self.token)
      .await
      .map_err(|why| ClientFailure::Unreachable(why.to_string()))?;
    let status = answer.status();
    if status.is_success() {
      return Ok(answer);
    }
    let body = answer.bytes().await.unwrap_or_default();

    Err(ClientFailure::Answered {
      status: status.as_u16(),
      answer: serde_json::from_slice(&body).ok(),
    })
  }

  async fn nothing(&self, request: RequestBuilder) -> Answer<()> {
    let answer = self.sent(request).await?;

    match answer.status() {
      StatusCode::NO_CONTENT => Ok(()),
      status => Err(ClientFailure::Unreadable(format!("{status} where 204 was due"))),
    }
  }

  async fn bytes(&self, request: RequestBuilder) -> Answer<Vec<u8>> {
    let answer = self.sent(request).await?;

    answer
      .bytes()
      .await
      .map(|bytes| bytes.to_vec())
      .map_err(|why| ClientFailure::Unreadable(why.to_string()))
  }

  fn get<Q: Serialize>(&self, segments: &[&str], query: &Q) -> RequestBuilder {
    self.request(Method::GET, segments).query(query)
  }

  fn send<B: Serialize>(&self, method: Method, segments: &[&str], body: &B) -> RequestBuilder {
    self.request(method, segments).json(body)
  }

  /// `GET /health`.
  pub async fn health(&self) -> Answer<Health> {
    self.answered(self.request(Method::GET, &["health"])).await
  }

  /// `GET /owner`.
  pub async fn owner(&self) -> Answer<Owner> {
    self.answered(self.request(Method::GET, &["owner"])).await
  }

  /// `GET /accounts/{account}/private-room`.
  pub async fn private_room(&self, account: i64) -> Answer<PrivateRoom> {
    self
      .answered(self.request(Method::GET, &["accounts", &account.to_string(), "private-room"]))
      .await
  }

  /// `GET /senders/{sender}/private-room`.
  pub async fn sender_private_room(&self, sender: i64) -> Answer<PrivateRoom> {
    self
      .answered(self.request(Method::GET, &["senders", &sender.to_string(), "private-room"]))
      .await
  }

  /// `GET /rooms`.
  pub async fn rooms(&self) -> Answer<Page<Room>> {
    self.answered(self.request(Method::GET, &["rooms"])).await
  }

  /// `POST /rooms`, added by the account `key` names, which the relation store holds as the room's owner.
  pub async fn add_room(&self, room: &AddRoom, key: &str) -> Answer<Room> {
    self.answered(as_caller(self.send(Method::POST, &["rooms"], room), key)).await
  }

  /// `POST /rooms`, starting a conversation on the chat service and adding the room it comes to, added by the
  /// account `key` names.
  pub async fn start_room(&self, start: &StartRoom, key: &str) -> Answer<Room> {
    self.answered(as_caller(self.send(Method::POST, &["rooms"], start), key)).await
  }

  /// `GET /rooms/{roomId}`.
  pub async fn room(&self, room_id: i64) -> Answer<Room> {
    self.answered(self.request(Method::GET, &["rooms", &room_id.to_string()])).await
  }

  /// `GET /rooms/{roomId}/registration`.
  pub async fn room_registration(&self, room_id: i64, by: &str) -> Answer<RoomRegistration> {
    #[derive(Serialize)]
    struct Asked<'a> {
      by: &'a str,
    }

    let room = room_id.to_string();

    self.answered(self.get(&["rooms", &room, "registration"], &Asked { by })).await
  }

  /// `GET /rooms/{roomId}/leaders`.
  pub async fn room_leaders(&self, room_id: i64) -> Answer<RoomLeaders> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "leaders"]))
      .await
  }

  /// `GET /rooms/{roomId}/archive`.
  pub async fn room_archive(&self, room_id: i64) -> Answer<RoomArchive> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "archive"]))
      .await
  }

  /// `PUT /rooms/{roomId}/archive`.
  pub async fn change_room_archive(&self, room_id: i64, by: &str, archived: bool) -> Answer<RoomArchive> {
    #[derive(Serialize)]
    struct Asked<'a> {
      by: &'a str,
    }

    let room = room_id.to_string();

    self
      .answered(
        self
          .request(Method::PUT, &["rooms", &room, "archive"])
          .query(&Asked { by })
          .json(&ChangeRoomArchive { archived }),
      )
      .await
  }

  /// `GET /rooms/{roomId}/title`.
  pub async fn room_title(&self, room_id: i64) -> Answer<RoomTitle> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "title"]))
      .await
  }

  /// `PUT /rooms/{roomId}/title`, for a room on the record alone.
  pub async fn change_room_title(&self, room_id: i64, title: &str) -> Answer<RoomTitle> {
    let room = room_id.to_string();

    self
      .answered(self.request(Method::PUT, &["rooms", &room, "title"]).json(&ChangeRoomTitle {
        title: title.to_owned(),
      }))
      .await
  }

  /// `GET /rooms/{roomId}/answerers`.
  pub async fn answerers(&self, room_id: i64) -> Answer<Answerers> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "answerers"]))
      .await
  }

  /// `GET /answerers`, narrowed to one room where one is named.
  pub async fn all_answerers(&self, room_id: Option<i64>) -> Answer<Page<RoomAnswerers>> {
    let request = match room_id {
      Some(room_id) => self.get(&["answerers"], &[("room", room_id.to_string())]),
      None => self.request(Method::GET, &["answerers"]),
    };

    self.answered(request).await
  }

  /// `GET /rooms/{roomId}/messages`.
  pub async fn messages(&self, room_id: i64, query: &MessageQuery) -> Answer<Page<Message>> {
    self.answered(self.get(&["rooms", &room_id.to_string(), "messages"], query)).await
  }

  /// `GET /rooms/{roomId}/messages/{messageId}`.
  pub async fn message(&self, room_id: i64, message_id: i64) -> Answer<Message> {
    self
      .answered(
        self.request(Method::GET, &["rooms", &room_id.to_string(), "messages", &message_id.to_string()]),
      )
      .await
  }

  /// `PUT /rooms/{roomId}/messages/{messageId}/speaker`: a line under an agent's own number filed as that agent's.
  pub async fn change_speaker(&self, room_id: i64, message_id: i64, agent_name: &str) -> Answer<Message> {
    let path = ["rooms", &room_id.to_string(), "messages", &message_id.to_string(), "speaker"];

    self
      .answered(self.request(Method::PUT, &path).json(&ChangeSpeaker {
        agent_name: agent_name.to_owned(),
      }))
      .await
  }

  /// `GET /rooms/{roomId}/messages/{messageId}/metadata`.
  pub async fn message_metadata(&self, room_id: i64, message_id: i64) -> Answer<MessageMetadata> {
    self
      .answered(self.request(
        Method::GET,
        &["rooms", &room_id.to_string(), "messages", &message_id.to_string(), "metadata"],
      ))
      .await
  }

  /// `GET /rooms/{roomId}/messages/{messageId}/files`.
  pub async fn message_files(&self, room_id: i64, message_id: i64) -> Answer<Page<FileEntry>> {
    self
      .answered(self.request(
        Method::GET,
        &["rooms", &room_id.to_string(), "messages", &message_id.to_string(), "files"],
      ))
      .await
  }

  /// `POST /rooms/{roomId}/file-fills`.
  pub async fn fill_files(&self, room_id: i64, fill: &FileFill) -> Answer<FileFills> {
    self
      .answered(self.send(Method::POST, &["rooms", &room_id.to_string(), "file-fills"], fill))
      .await
  }

  /// `POST /rooms/{roomId}/line-mends`.
  pub async fn mend_lines(&self, room_id: i64, mend: &LineMend) -> Answer<LineMends> {
    self
      .answered(self.send(Method::POST, &["rooms", &room_id.to_string(), "line-mends"], mend))
      .await
  }

  /// `GET /rooms/{roomId}/messages/{messageId}/files/{place}`.
  pub async fn message_file(
    &self,
    room_id: i64,
    message_id: i64,
    place: usize,
    download: bool,
  ) -> Answer<Vec<u8>> {
    let mut request = self.request(
      Method::GET,
      &[
        "rooms",
        &room_id.to_string(),
        "messages",
        &message_id.to_string(),
        "files",
        &place.to_string(),
      ],
    );
    if download {
      request = request.query(&[("download", "true")]);
    }

    self.bytes(request).await
  }

  /// `GET /rooms/{roomId}/messages/{messageId}/sender-is-owner`.
  pub async fn sender_is_owner(&self, room_id: i64, message_id: i64) -> Answer<Value> {
    self
      .answered(self.request(
        Method::GET,
        &["rooms", &room_id.to_string(), "messages", &message_id.to_string(), "sender-is-owner"],
      ))
      .await
  }

  /// `GET /rooms/{roomId}/day-start`.
  pub async fn day_start(&self, room_id: i64, from: i64) -> Answer<Value> {
    self
      .answered(self.get(&["rooms", &room_id.to_string(), "day-start"], &[("from", from.to_string())]))
      .await
  }

  /// `GET /rooms/{roomId}/message-hits`.
  pub async fn message_hits(&self, room_id: i64, q: &str) -> Answer<MessageHits> {
    self
      .answered(self.get(&["rooms", &room_id.to_string(), "message-hits"], &[("q", q)]))
      .await
  }

  /// `GET /rooms/{roomId}/pictures`.
  pub async fn pictures(&self, room_id: i64, query: &PictureQuery) -> Answer<Pictures> {
    self.answered(self.get(&["rooms", &room_id.to_string(), "pictures"], query)).await
  }

  /// `GET /avatars`.
  pub async fn avatars(&self, query: &AvatarQuery) -> Answer<Avatars> {
    self.answered(self.get(&["avatars"], query)).await
  }

  /// `GET /rooms/{roomId}/avatar`.
  pub async fn room_avatar(&self, room_id: i64) -> Answer<Vec<u8>> {
    self.bytes(self.request(Method::GET, &["rooms", &room_id.to_string(), "avatar"])).await
  }

  /// `GET /people/{personId}/avatar`.
  pub async fn person_avatar(&self, person_id: i64) -> Answer<Vec<u8>> {
    self
      .bytes(self.request(Method::GET, &["people", &person_id.to_string(), "avatar"]))
      .await
  }

  /// `GET /rooms/{roomId}/figures`.
  pub async fn figures(&self, room_id: i64, zone: Option<&str>) -> Answer<Figures> {
    let request = match zone {
      Some(zone) => self.get(&["rooms", &room_id.to_string(), "figures"], &[("zone", zone)]),
      None => self.request(Method::GET, &["rooms", &room_id.to_string(), "figures"]),
    };

    self.answered(request).await
  }

  /// `GET /rooms/{roomId}/window`.
  pub async fn window(&self, room_id: i64) -> Answer<Window> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "window"]))
      .await
  }

  /// `GET /rooms/{roomId}/situation`.
  pub async fn situation(&self, room_id: i64) -> Answer<RoomSituation> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "situation"]))
      .await
  }

  /// `GET /providers`.
  pub async fn providers(&self) -> Answer<Page<Provider>> {
    self.answered(self.request(Method::GET, &["providers"])).await
  }

  /// `GET /providers/{key}/rooms`.
  pub async fn account_rooms(
    &self,
    key: &str,
    after: Option<i64>,
    limit: Option<i64>,
    account_id: Option<i64>,
  ) -> Answer<Page<AccountRoom>> {
    let query = [("after", after), ("limit", limit), ("accountId", account_id)];
    let given: Vec<(&str, i64)> =
      query.iter().filter_map(|(name, value)| value.map(|value| (*name, value))).collect();

    self.answered(self.get(&["providers", key, "rooms"], &given)).await
  }

  /// `GET /providers/{key}/keeping`.
  pub async fn service_keeping(&self, key: &str, account: Option<i64>) -> Answer<ServiceKeeping> {
    let given: Vec<(&str, i64)> = account.map(|account| ("account", account)).into_iter().collect();

    self.answered(self.get(&["providers", key, "keeping"], &given)).await
  }

  /// `PUT /providers/{key}/keeping`: the service's choice, or the person's own where `account` names one.
  pub async fn set_service_keeping(
    &self,
    key: &str,
    account: Option<i64>,
    keeping: &ServiceKeeping,
  ) -> Answer<ServiceKeeping> {
    let given: Vec<(&str, i64)> = account.map(|account| ("account", account)).into_iter().collect();

    self
      .answered(self.send(Method::PUT, &["providers", key, "keeping"], keeping).query(&given))
      .await
  }

  /// `PUT /rooms/{roomId}/keeping`.
  pub async fn set_room_keeping(&self, room_id: i64, keeping: &RoomKeeping) -> Answer<RoomKeeping> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "keeping"], keeping))
      .await
  }

  /// `PUT /rooms/{roomId}/own-program`.
  pub async fn set_own_program(&self, room_id: i64, own: &OwnProgram) -> Answer<OwnProgram> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "own-program"], own))
      .await
  }

  /// `PUT /rooms/{roomId}/supervisors/{supervisorName}/own-program`.
  pub async fn set_supervisor_own_program(
    &self,
    room_id: i64,
    supervisor_name: &str,
    own: &OwnProgram,
  ) -> Answer<SupervisorOwnProgram> {
    let path = ["rooms", &room_id.to_string(), "supervisors", supervisor_name, "own-program"];

    self.answered(self.send(Method::PUT, &path, own)).await
  }

  /// `PUT /rooms/{roomId}/listed`.
  pub async fn set_listed(&self, room_id: i64, listed: &Listed) -> Answer<Listed> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "listed"], listed))
      .await
  }

  /// `PUT /rooms/{roomId}/holder`.
  pub async fn set_holder(&self, room_id: i64, holder: &Holder) -> Answer<Holder> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "holder"], holder))
      .await
  }

  /// `PUT /rooms/{roomId}/avatar-mode`, by an account that governs the room.
  pub async fn set_avatar_mode(&self, room_id: i64, by: &str, avatar_mode: bool) -> Answer<AvatarMode> {
    #[derive(Serialize)]
    struct Asked<'a> {
      by: &'a str,
    }

    let room = room_id.to_string();

    self
      .answered(
        self
          .request(Method::PUT, &["rooms", &room, "avatar-mode"])
          .query(&Asked { by })
          .json(&AvatarMode { avatar_mode }),
      )
      .await
  }

  /// `PUT /rooms/{roomId}/brief`.
  pub async fn set_brief(&self, room_id: i64, brief: &RoomBrief) -> Answer<RoomBrief> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "brief"], brief))
      .await
  }

  /// `GET /rooms/{roomId}/program-room`.
  pub async fn program_room(&self, room_id: i64) -> Answer<ProgramRoom> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "program-room"]))
      .await
  }

  /// `PUT /rooms/{roomId}/program-room`, by an account that governs the room.
  pub async fn link_program_room(&self, room_id: i64, link: &ProgramRoomLink) -> Answer<ProgramRoom> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "program-room"], link))
      .await
  }

  /// `DELETE /rooms/{roomId}/program-room`, as an account that governs the room, or naming the room it is linked
  /// to.
  pub async fn unlink_program_room(
    &self,
    room_id: i64,
    by: Option<i64>,
    program_room: Option<i64>,
  ) -> Answer<ProgramRoom> {
    let query = [("by", by), ("programRoom", program_room)];
    let given: Vec<(&str, i64)> =
      query.iter().filter_map(|(name, value)| value.map(|value| (*name, value))).collect();
    let room = room_id.to_string();

    self
      .answered(self.request(Method::DELETE, &["rooms", &room, "program-room"]).query(&given))
      .await
  }

  /// `GET /rooms/{roomId}/program-rooms`: the rooms linked to the room's program.
  pub async fn linked_program_rooms(&self, room_id: i64) -> Answer<Page<LinkedProgramRoom>> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "program-rooms"]))
      .await
  }

  /// `GET /program-rooms`: the rooms the account may link to a program.
  pub async fn linkable_program_rooms(&self, by: i64) -> Answer<Page<LinkableProgramRoom>> {
    self.answered(self.request(Method::GET, &["program-rooms"]).query(&[("by", by)])).await
  }

  /// `GET /rooms/{roomId}/speaking`: of every supervisor's rounds there where none is named, and of the one who
  /// said `message` where it is named.
  pub async fn room_speaking(
    &self,
    room_id: i64,
    supervisor: Option<&str>,
    message: Option<i64>,
  ) -> Answer<RoomSpeaking> {
    let query = [
      ("supervisor", supervisor.map(str::to_owned)),
      ("message", message.map(|message| message.to_string())),
    ];
    let given: Vec<(&str, String)> =
      query.into_iter().filter_map(|(name, value)| value.map(|value| (name, value))).collect();
    let room = room_id.to_string();

    self
      .answered(self.request(Method::GET, &["rooms", &room, "speaking"]).query(&given))
      .await
  }

  /// `GET /providers/{key}/contacts`: the contacts of the service's own account, or of the account `account_id`
  /// names.
  pub async fn account_contacts(
    &self,
    key: &str,
    after: Option<i64>,
    limit: Option<i64>,
    account_id: Option<i64>,
  ) -> Answer<Page<AccountContact>> {
    let query = [("after", after), ("limit", limit), ("accountId", account_id)];
    let given: Vec<(&str, i64)> =
      query.iter().filter_map(|(name, value)| value.map(|value| (*name, value))).collect();

    self.answered(self.get(&["providers", key, "contacts"], &given)).await
  }

  /// `GET /rooms/{roomId}/providers`.
  pub async fn room_providers(&self, room_id: i64) -> Answer<RoomProviders> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "providers"]))
      .await
  }

  /// `GET /rooms/{roomId}/members`.
  pub async fn room_members(&self, room_id: i64) -> Answer<RoomMembers> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "members"]))
      .await
  }

  /// `GET /rooms/{roomId}/audience`.
  pub async fn room_audience(&self, room_id: i64, agent: &str) -> Answer<RoomAudience> {
    self
      .answered(self.get(&["rooms", &room_id.to_string(), "audience"], &[("agent", agent.to_owned())]))
      .await
  }

  /// `GET /rooms/{roomId}/accounts`.
  pub async fn room_accounts(&self, room_id: i64) -> Answer<RoomAccounts> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "accounts"]))
      .await
  }

  /// `PUT /rooms/{roomId}/accounts/{account}`.
  pub async fn let_in(&self, room_id: i64, account: i64, by: i64) -> Answer<RoomAccount> {
    let path = ["rooms", &room_id.to_string(), "accounts", &account.to_string()];

    self.answered(self.send(Method::PUT, &path, &LetIn { by })).await
  }

  /// `POST /rooms/{roomId}/accounts`.
  pub async fn let_in_several(&self, room_id: i64, asked: &LetInSeveral) -> Answer<LetInAccounts> {
    self
      .answered(self.send(Method::POST, &["rooms", &room_id.to_string(), "accounts"], asked))
      .await
  }

  /// `POST /rooms/{roomId}/unit-accounts`.
  pub async fn let_in_unit(&self, room_id: i64, asked: &LetInUnit) -> Answer<LetInUnitAccounts> {
    self
      .answered(self.send(Method::POST, &["rooms", &room_id.to_string(), "unit-accounts"], asked))
      .await
  }

  /// `DELETE /rooms/{roomId}/accounts/{account}`, the member itself as `by` where it leaves.
  pub async fn take_out(&self, room_id: i64, account: i64, by: i64) -> Answer<()> {
    let path = ["rooms", &room_id.to_string(), "accounts", &account.to_string()];

    self.nothing(self.request(Method::DELETE, &path).query(&[("by", by.to_string())])).await
  }

  /// `GET /accounts/{account}/voices`.
  pub async fn account_voices(&self, account: i64) -> Answer<AccountVoices> {
    let asked = self.request(Method::GET, &["accounts", &account.to_string(), "voices"]);

    self.answered(asked).await
  }

  /// `DELETE /accounts/{account}/voices/{key}`.
  pub async fn delete_account_voice(&self, account: i64, key: &str) -> Answer<()> {
    let path = ["accounts", &account.to_string(), "voices", key];

    self.nothing(self.request(Method::DELETE, &path)).await
  }

  /// `GET /accounts/{account}/removal`, asked as the administrator `key` names.
  pub async fn account_removal(&self, account: i64, key: &str) -> Answer<RemovalCounts> {
    let asked = self.request(Method::GET, &["accounts", &account.to_string(), "removal"]);

    self.answered(as_caller(asked, key)).await
  }

  /// `DELETE /accounts/{account}`, asked as the administrator `key` names.
  pub async fn remove_account(&self, account: i64, key: &str) -> Answer<RemovalTaken> {
    let asked = self.request(Method::DELETE, &["accounts", &account.to_string()]);

    self.answered(as_caller(asked, key)).await
  }

  /// `GET /org-units/{unit}/removal`, asked as the administrator `key` names.
  pub async fn org_unit_removal(&self, unit: i64, company: i64, key: &str) -> Answer<RemovalCounts> {
    let asked = self.get(&["org-units", &unit.to_string(), "removal"], &[("company", company.to_string())]);

    self.answered(as_caller(asked, key)).await
  }

  /// `DELETE /org-units/{unit}`, asked as the administrator `key` names.
  pub async fn remove_org_unit(&self, unit: i64, company: i64, key: &str) -> Answer<RemovalTaken> {
    let asked = self
      .request(Method::DELETE, &["org-units", &unit.to_string()])
      .query(&[("company", company.to_string())]);

    self.answered(as_caller(asked, key)).await
  }

  /// `PUT /accounts/{account}/presence`.
  pub async fn account_presence(&self, account: i64, presence: &AccountPresence) -> Answer<()> {
    self
      .nothing(self.send(Method::PUT, &["accounts", &account.to_string(), "presence"], presence))
      .await
  }

  /// `POST /rooms/{roomId}/typing`.
  pub async fn account_typing(&self, room_id: i64, typing: &AccountTyping) -> Answer<()> {
    self
      .nothing(self.send(Method::POST, &["rooms", &room_id.to_string(), "typing"], typing))
      .await
  }

  /// `PUT /rooms/{roomId}/providers`.
  pub async fn choose_providers(&self, room_id: i64, chosen: &ChooseProviders) -> Answer<RoomProviders> {
    self
      .answered(self.send(Method::PUT, &["rooms", &room_id.to_string(), "providers"], chosen))
      .await
  }

  /// `GET /rooms/{roomId}/roads`.
  pub async fn road(&self, room_id: i64) -> Answer<Road> {
    self
      .answered(self.request(Method::GET, &["rooms", &room_id.to_string(), "roads"]))
      .await
  }

  /// `GET /rooms/{roomId}/own-number`.
  pub async fn own_number(&self, room_id: i64, agent_name: &str) -> Answer<OwnNumber> {
    self
      .answered(
        self.get(&["rooms", &room_id.to_string(), "own-number"], &[("agentName", agent_name.to_owned())]),
      )
      .await
  }

  /// `GET /rooms/{roomId}/spoke-between`.
  pub async fn spoke_between(&self, room_id: i64, person: i64, from: i64, to: i64) -> Answer<Spoke> {
    self
      .answered(self.get(
        &["rooms", &room_id.to_string(), "spoke-between"],
        &[("person", person.to_string()), ("from", from.to_string()), ("to", to.to_string())],
      ))
      .await
  }

  /// `GET /rooms/{roomId}/people`.
  pub async fn room_people(&self, room_id: i64, ids: &[i64]) -> Answer<Page<Person>> {
    self
      .answered(self.get(&["rooms", &room_id.to_string(), "people"], &[("ids", joined(ids))]))
      .await
  }

  /// `GET /rooms/{roomId}/owner-spoke`.
  pub async fn owner_spoke(
    &self,
    room_id: i64,
    person: i64,
    before: i64,
    window_ms: i64,
  ) -> Answer<OwnerSpoke> {
    self
      .answered(self.get(
        &["rooms", &room_id.to_string(), "owner-spoke"],
        &[
          ("person", person.to_string()),
          ("before", before.to_string()),
          ("windowMs", window_ms.to_string()),
        ],
      ))
      .await
  }

  /// `POST /rooms/{roomId}/read-marks`.
  pub async fn keep_marks(&self, room_id: i64, agent_name: &str, message_ids: &[i64]) -> Answer<()> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Keep<'a> {
      agent_name: &'a str,
      message_ids: &'a [i64],
    }

    self
      .nothing(self.send(
        Method::POST,
        &["rooms", &room_id.to_string(), "read-marks"],
        &Keep {
          agent_name,
          message_ids,
        },
      ))
      .await
  }

  /// `DELETE /rooms/{roomId}/read-marks`.
  pub async fn forget_marks(&self, room_id: i64, agent_name: &str) -> Answer<Forgotten> {
    self
      .answered(
        self
          .request(Method::DELETE, &["rooms", &room_id.to_string(), "read-marks"])
          .query(&[("agentName", agent_name.to_owned())]),
      )
      .await
  }

  /// `GET /rooms/{roomId}/notices`.
  pub async fn notices(&self, room_id: i64, query: &NoticeQuery) -> Answer<Page<Notice>> {
    self.answered(self.get(&["rooms", &room_id.to_string(), "notices"], query)).await
  }

  /// `POST /rooms/{roomId}/notices`.
  pub async fn notice(&self, room_id: i64, fact: Value) -> Answer<Created> {
    self
      .answered(self.send(Method::POST, &["rooms", &room_id.to_string(), "notices"], &fact))
      .await
  }

  /// `GET /people`.
  pub async fn people(&self, ids: &[i64]) -> Answer<Page<Person>> {
    self.answered(self.get(&["people"], &[("ids", joined(ids))])).await
  }

  /// `POST /instructions`.
  pub async fn queue_instruction(&self, instruction: &InstructionRequest) -> Answer<Created> {
    self.answered(self.send(Method::POST, &["instructions"], instruction)).await
  }

  /// `GET /instructions/{instructionId}`.
  pub async fn instruction(&self, instruction_id: i64) -> Answer<Instruction> {
    self
      .answered(self.request(Method::GET, &["instructions", &instruction_id.to_string()]))
      .await
  }

  /// `POST /sends`.
  pub async fn send_tool(&self, request: &SendRequest) -> Answer<SendAnswer> {
    self.answered(self.send(Method::POST, &["sends"], request)).await
  }

  /// `POST /talks`.
  pub async fn talk(&self, talk: &Talk) -> Answer<TalkAnswer> {
    self.answered(self.send(Method::POST, &["talks"], talk)).await
  }

  /// `POST /handoffs/{sessionId}`: the file the standing session wrote, or none where it wrote nothing; the
  /// session is named as the agency names it, the supervisor's name or `<supervisor>@own-<room>`.
  pub async fn hand_off(&self, session_id: &str, asked: &HandoffAsked) -> Answer<Option<HandoffWritten>> {
    let answer = self.sent(self.send(Method::POST, &["handoffs", session_id], asked)).await?;

    if answer.status() == StatusCode::NO_CONTENT {
      return Ok(None);
    }

    let bytes = answer.bytes().await.map_err(|why| ClientFailure::Unreadable(why.to_string()))?;

    serde_json::from_slice(&bytes)
      .map(Some)
      .map_err(|why| ClientFailure::Unreadable(why.to_string()))
  }

  /// `POST /handovers/{agentName}`: the agent's one session hands over at its next round.
  pub async fn hand_over(&self, agent_name: &str, asked: &HandoverAsked) -> Answer<HandoverPending> {
    self.answered(self.send(Method::POST, &["handovers", agent_name], asked)).await
  }

  /// `POST /lines/{agentName}`: a fixed line kept in the agent's owner's private room, in its record alone.
  pub async fn keep_line(&self, agent_name: &str, asked: &KeptLineAsked) -> Answer<KeptLine> {
    self.answered(self.send(Method::POST, &["lines", agent_name], asked)).await
  }

  /// `POST /events`.
  pub async fn publish_event(&self, event: &PublishedEvent) -> Answer<Created> {
    self.answered(self.send(Method::POST, &["events"], event)).await
  }

  /// `GET /live`.
  pub async fn live(&self) -> Answer<Live> {
    self.answered(self.request(Method::GET, &["live"])).await
  }

  /// `POST /hooks/{point}`.
  pub async fn hook(&self, point: &str, ask: Value) -> Answer<HookAnswer> {
    self.answered(self.send(Method::POST, &["hooks", point], &ask)).await
  }

  /// `GET /room-moves`.
  pub async fn room_moves(&self) -> Answer<Page<RoomMoved>> {
    self.answered(self.request(Method::GET, &["room-moves"])).await
  }

  /// `GET /rounds/openings`.
  pub async fn openings(&self, room_id: i64, rounds: &[String]) -> Answer<Page<RoundOpening>> {
    self
      .answered(
        self.get(&["rounds", "openings"], &[("room", room_id.to_string()), ("rounds", rounds.join(","))]),
      )
      .await
  }

  /// `GET /rounds/openings/{instructionId}`.
  pub async fn opening(&self, room_id: i64, instruction_id: i64) -> Answer<OpeningText> {
    self
      .answered(
        self.get(&["rounds", "openings", &instruction_id.to_string()], &[("room", room_id.to_string())]),
      )
      .await
  }

  /// `POST /supervisors`.
  pub async fn add_supervisor(&self, supervisor: &SupervisorRequest) -> Answer<SupervisorAdded> {
    self.answered(self.send(Method::POST, &["supervisors"], supervisor)).await
  }

  /// `DELETE /supervisors/{supervisorName}`.
  pub async fn remove_supervisor(
    &self,
    name: &str,
    by: Option<&str>,
    forget_brain: bool,
    force: bool,
  ) -> Answer<()> {
    let mut request = self
      .request(Method::DELETE, &["supervisors", name])
      .query(&[("forgetBrain", forget_brain), ("force", force)]);
    if let Some(by) = by {
      request = request.query(&[("by", by)]);
    }

    self.nothing(request).await
  }

  /// `POST /supervisors/{supervisorName}/resets`.
  pub async fn reset_supervisor(&self, name: &str, reset: &SupervisorReset) -> Answer<Value> {
    self.answered(self.send(Method::POST, &["supervisors", name, "resets"], reset)).await
  }

  /// `GET /supervisors/{supervisorName}/rooms`.
  pub async fn supervisor_rooms(&self, name: &str) -> Answer<Page<SupervisorRoom>> {
    self.answered(self.request(Method::GET, &["supervisors", name, "rooms"])).await
  }

  /// `GET /supervisors/{supervisorName}/watches`: every room's, or one room's where one is named.
  pub async fn answer_watches(&self, name: &str, chat: Option<i64>) -> Answer<Page<AnswerWatch>> {
    let query: Vec<(&str, String)> = chat.map(|chat| ("chat", chat.to_string())).into_iter().collect();

    self.answered(self.get(&["supervisors", name, "watches"], &query)).await
  }

  /// `POST /supervisors/{supervisorName}/watches`.
  pub async fn open_answer_watch(&self, name: &str, watch: &AnswerWatchRequest) -> Answer<AnswerWatch> {
    self.answered(self.send(Method::POST, &["supervisors", name, "watches"], watch)).await
  }

  /// `DELETE /supervisors/{supervisorName}/watches/{watchId}`.
  pub async fn close_answer_watch(&self, name: &str, id: i64) -> Answer<AnswerWatchClosed> {
    let id = id.to_string();

    self
      .answered(self.request(Method::DELETE, &["supervisors", name, "watches", &id]))
      .await
  }

  /// `GET /acting-account`: the named agent's own owner account; a call naming none is refused `no-agent`.
  pub async fn acting_account(&self, supervisor: Option<&str>) -> Answer<ActingAccount> {
    let query: Vec<(&str, String)> =
      supervisor.map(|name| ("supervisor", name.to_owned())).into_iter().collect();

    self.answered(self.get(&["acting-account"], &query)).await
  }

  /// `GET /acting-account` for a call made from `room`: `personalRound` is judged by that room's rounds alone, and
  /// with no room as [`Self::acting_account`] judges it.
  pub async fn acting_account_in_room(&self, supervisor: &str, room: Option<i64>) -> Answer<ActingAccount> {
    let mut query = vec![("supervisor", supervisor.to_owned())];

    query.extend(room.map(|room| ("room", room.to_string())));

    self.answered(self.get(&["acting-account"], &query)).await
  }

  /// `GET /acting-ground`: whose ground the named agent stands on and the folders of that ground.
  pub async fn acting_ground(&self, supervisor: &str) -> Answer<ActingGround> {
    self
      .answered(self.get(&["acting-ground"], &[("supervisor", supervisor.to_owned())]))
      .await
  }

  /// `GET /default-answerer`.
  pub async fn default_answerer(&self) -> Answer<DefaultAnswerer> {
    self.answered(self.request(Method::GET, &["default-answerer"])).await
  }

  /// `PUT /default-answerer`.
  pub async fn set_default_answerer(&self, answerer: &DefaultAnswerer) -> Answer<DefaultAnswerer> {
    self.answered(self.send(Method::PUT, &["default-answerer"], answerer)).await
  }
}

fn joined(ids: &[i64]) -> String {
  ids.iter().map(i64::to_string).collect::<Vec<String>>().join(",")
}

/// The error shape a refusal carries, for a caller matching on its code.
pub fn wire_error(answer: &ClientFailure) -> Option<&WireError> {
  match answer {
    ClientFailure::Answered { answer, .. } => answer.as_ref(),
    _ => None,
  }
}

// A request carrying the console relay's name for the account acting, its user id, as `Owner-Key`.
fn as_caller(asked: RequestBuilder, key: &str) -> RequestBuilder {
  asked.header("Owner-Key", key)
}
