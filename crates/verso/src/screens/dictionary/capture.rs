//! Read-only desktop receipts for the production lookup owner. No test data or
//! provider simulation enters the application through this surface.
use super::*;
impl Lookup {
    pub fn capture_state(&self, t: &Theme) -> serde_json::Value {
        let rect = |r: Rect| [r.x, r.y, r.w, r.h];
        let mut state = serde_json::json!({"rect":rect(self.rect(t)),"fixed":self.fixed,"expanded":self.tall(),"tab":self.tabs.current().index(),"depth":self.history.len(),"original":self.original,"query":self.query,"keyboard":self.keyboard.visible,"heading":rect(self.heading),"resize":rect(self.expand.rect()),"history":rect(self.back.rect()),"close":rect(self.close.rect()),"toolbar":rect(self.toolbar),"modes":self.tabs.capture_targets(),"actions":self.actions.iter().map(|b|rect(b.rect())).collect::<Vec<_>>(),"body":rect(self.body),"page":self.pager.page,"pages":self.pager.pages,"incomplete":self.pager.incomplete,"pending":self.pending,"dictionary_state":match self.state{State::Definition{..}=>"definition",State::Missing=>"missing",State::Disabled=>"disabled",State::NoResult=>"no_result",State::Error(_)=>"unavailable"},"online_error":self.tabs.error().is_some(),"waiting":self.tabs.waiting(),"wikipedia_matches":self.tabs.wikipedia().matches().len(),"article_open":self.tabs.wikipedia().opened(),"answered_provider":self.tabs.translate().answered_provider().map(|p|p.short_name()),"matches":self.matches.len(),"dictionary":self.selected,"dictionary_picker":rect(self.switcher.rect()),"previous_match":rect(self.previous.rect()),"next_match":rect(self.next.rect()),"edition":rect(self.edition.rect()),"from":rect(self.source.rect()),"to":rect(self.target.rect()),"provider":rect(self.service.rect()),"other_matches":rect(self.other_matches.rect()),"retry":rect(self.retry.rect()),"picker":self.picker.as_ref().map(|p|p.capture()),"chooser":self.chooser.as_ref().map(|(_,c)|c.capture()),"pagination":self.navigation.capture()});
        state.as_object_mut().unwrap().extend(serde_json::json!({"selection_actions_enabled":self.actions.iter().map(|b|b.enabled).collect::<Vec<_>>(),"match_counter":rect(self.hit_count),"article_title":self.tabs.wikipedia().article_title(),"from_code":self.tabs.translate().source_code(self.tabs.languages()),"to_code":self.tabs.languages().target.map(translate::display_code),"divider":self.divider}).as_object().unwrap().clone());
        state["definition_blocks"] = serde_json::json!(match &self.state {
            State::Definition { entries, .. } => entries.iter().flat_map(|e| e.blocks.iter()).map(|b| serde_json::json!({"text":b.text,"depth":b.depth,"spans":b.spans.iter().map(|s|serde_json::json!({"start":s.start,"end":s.end,"bold":s.style.contains(Style::BOLD),"italic":s.style.contains(Style::ITALIC),"link":s.style.contains(Style::LINK)})).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            _ => vec![],
        });
        state
    }
}
