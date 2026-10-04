use super::core::KeveraCore;
use crate::{
    error::CoreError,
    prompt::{
        CustomPromptModule, ExampleDialogueRole, ExampleDialogueTurn, LayoutEntryKind,
        PromptLayoutEntry, PromptModulePlacement, PromptModuleRole, PromptPreset,
        PromptPresetSummary,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPresetSummaryView {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPresetInput {
    pub name: String,
    pub system_prompt: String,
    pub scenario: String,
    pub example_dialogue: Vec<ExampleDialogueTurnInput>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptPresetView {
    pub id: String,
    pub name: String,
    pub system_prompt: String,
    pub scenario: String,
    pub example_dialogue: Vec<ExampleDialogueTurnView>,
    pub custom_modules: Vec<CustomPromptModuleView>,
    pub layout: Vec<PromptLayoutEntryView>,
    pub is_default: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExampleDialogueRoleView {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExampleDialogueTurnInput {
    pub role: ExampleDialogueRoleView,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExampleDialogueTurnView {
    pub role: ExampleDialogueRoleView,
    pub content: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptModuleRoleView {
    System,
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptModulePlacementView {
    Relative,
    InChat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutEntryKindView {
    Anchor,
    Module,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptLayoutEntryView {
    pub entry_kind: LayoutEntryKindView,
    pub entry_id: String,
    pub position: i64,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomPromptModuleView {
    pub interop: Option<super::interop::PromptInteropView>,
    pub id: String,
    pub name: String,
    pub content: String,
    pub enabled: bool,
    pub order: u32,
    pub role: PromptModuleRoleView,
    pub placement: PromptModulePlacementView,
    pub injection_depth: u32,
    pub triggers: Vec<String>,
}

impl From<ExampleDialogueRoleView> for ExampleDialogueRole {
    fn from(value: ExampleDialogueRoleView) -> Self {
        match value {
            ExampleDialogueRoleView::User => Self::User,
            ExampleDialogueRoleView::Assistant => Self::Assistant,
        }
    }
}

impl From<ExampleDialogueRole> for ExampleDialogueRoleView {
    fn from(value: ExampleDialogueRole) -> Self {
        match value {
            ExampleDialogueRole::User => Self::User,
            ExampleDialogueRole::Assistant => Self::Assistant,
        }
    }
}

impl From<PromptModuleRole> for PromptModuleRoleView {
    fn from(value: PromptModuleRole) -> Self {
        match value {
            PromptModuleRole::System => Self::System,
            PromptModuleRole::User => Self::User,
            PromptModuleRole::Assistant => Self::Assistant,
        }
    }
}

impl From<PromptModulePlacement> for PromptModulePlacementView {
    fn from(value: PromptModulePlacement) -> Self {
        match value {
            PromptModulePlacement::Relative => Self::Relative,
            PromptModulePlacement::InChat => Self::InChat,
        }
    }
}

impl From<LayoutEntryKind> for LayoutEntryKindView {
    fn from(value: LayoutEntryKind) -> Self {
        match value {
            LayoutEntryKind::Anchor => Self::Anchor,
            LayoutEntryKind::Module => Self::Module,
        }
    }
}

impl From<PromptLayoutEntry> for PromptLayoutEntryView {
    fn from(value: PromptLayoutEntry) -> Self {
        Self {
            entry_kind: value.entry_kind.into(),
            entry_id: value.entry_id,
            position: value.position,
            enabled: value.enabled,
        }
    }
}

impl From<CustomPromptModule> for CustomPromptModuleView {
    fn from(value: CustomPromptModule) -> Self {
        Self {
            interop: value.interop.map(Into::into),
            id: value.id,
            name: value.name,
            content: value.content,
            enabled: value.enabled,
            order: value.order,
            role: value.role.into(),
            placement: value.placement.into(),
            injection_depth: value.injection_depth,
            triggers: value.triggers,
        }
    }
}

impl From<PromptPresetSummary> for PromptPresetSummaryView {
    fn from(value: PromptPresetSummary) -> Self {
        Self {
            id: value.id,
            name: value.name,
            is_default: value.is_default,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl From<PromptPreset> for PromptPresetView {
    fn from(value: PromptPreset) -> Self {
        Self {
            id: value.id,
            name: value.name,
            system_prompt: value.system_prompt,
            scenario: value.scenario,
            example_dialogue: value
                .example_dialogue
                .into_iter()
                .map(|turn| ExampleDialogueTurnView {
                    role: turn.role.into(),
                    content: turn.content,
                })
                .collect(),
            custom_modules: value.custom_modules.into_iter().map(Into::into).collect(),
            layout: value.layout.into_iter().map(Into::into).collect(),
            is_default: value.is_default,
            created_at_ms: value.created_at_ms,
            updated_at_ms: value.updated_at_ms,
        }
    }
}

impl KeveraCore {
    pub fn create_prompt_preset(
        &self,
        input: PromptPresetInput,
    ) -> Result<PromptPresetView, CoreError> {
        let example_dialogue: Vec<ExampleDialogueTurn> = input
            .example_dialogue
            .into_iter()
            .map(|turn| ExampleDialogueTurn {
                role: turn.role.into(),
                content: turn.content,
            })
            .collect();
        self.inner
            .storage
            .create_prompt_preset(
                &input.name,
                &input.system_prompt,
                &input.scenario,
                &example_dialogue,
            )
            .map(Into::into)
    }

    pub fn list_prompt_presets(&self) -> Result<Vec<PromptPresetSummaryView>, CoreError> {
        self.inner
            .storage
            .list_prompt_presets()
            .map(|items| items.into_iter().map(Into::into).collect())
    }

    pub fn get_prompt_preset(&self, id: String) -> Result<Option<PromptPresetView>, CoreError> {
        self.inner
            .storage
            .get_prompt_preset(&id)
            .map(|opt| opt.map(Into::into))
    }

    pub fn update_prompt_preset(
        &self,
        id: String,
        input: PromptPresetInput,
    ) -> Result<PromptPresetView, CoreError> {
        let example_dialogue: Vec<ExampleDialogueTurn> = input
            .example_dialogue
            .into_iter()
            .map(|turn| ExampleDialogueTurn {
                role: turn.role.into(),
                content: turn.content,
            })
            .collect();
        self.inner
            .storage
            .update_prompt_preset_fields(
                &id,
                &input.name,
                &input.system_prompt,
                &input.scenario,
                &example_dialogue,
            )
            .map(Into::into)
    }

    pub fn duplicate_prompt_preset(&self, id: String) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .duplicate_prompt_preset(&id)
            .map(Into::into)
    }

    pub fn delete_prompt_preset(&self, id: String) -> Result<(), CoreError> {
        self.inner.storage.delete_prompt_preset(&id)
    }

    pub fn delete_custom_prompt_from_preset(
        &self,
        preset_id: String,
        module_id: String,
    ) -> Result<PromptPresetView, CoreError> {
        self.inner
            .storage
            .delete_custom_prompt_from_preset(&preset_id, &module_id)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_custom_prompt_to_preset_v2(
        &self,
        preset_id: String,
        name: String,
        content: String,
        role: PromptModuleRoleView,
        placement: PromptModulePlacementView,
        injection_depth: u32,
        triggers: Vec<String>,
    ) -> Result<PromptPresetView, CoreError> {
        let domain_role = match role {
            PromptModuleRoleView::User => crate::prompt::PromptModuleRole::User,
            PromptModuleRoleView::Assistant => crate::prompt::PromptModuleRole::Assistant,
            PromptModuleRoleView::System => crate::prompt::PromptModuleRole::System,
        };
        let domain_placement = match placement {
            PromptModulePlacementView::InChat => crate::prompt::PromptModulePlacement::InChat,
            PromptModulePlacementView::Relative => crate::prompt::PromptModulePlacement::Relative,
        };
        self.inner.storage.add_custom_prompt_to_preset_v2(
            &preset_id,
            &name,
            &content,
            domain_role,
            domain_placement,
            injection_depth,
            triggers,
        )?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_custom_prompt_in_preset_v2(
        &self,
        preset_id: String,
        module_id: String,
        name: String,
        content: String,
        enabled: bool,
        role: PromptModuleRoleView,
        placement: PromptModulePlacementView,
        injection_depth: u32,
        triggers: Vec<String>,
    ) -> Result<PromptPresetView, CoreError> {
        let domain_role = match role {
            PromptModuleRoleView::User => crate::prompt::PromptModuleRole::User,
            PromptModuleRoleView::Assistant => crate::prompt::PromptModuleRole::Assistant,
            PromptModuleRoleView::System => crate::prompt::PromptModuleRole::System,
        };
        let domain_placement = match placement {
            PromptModulePlacementView::InChat => crate::prompt::PromptModulePlacement::InChat,
            PromptModulePlacementView::Relative => crate::prompt::PromptModulePlacement::Relative,
        };
        self.inner.storage.update_custom_prompt_in_preset_v2(
            &preset_id,
            &module_id,
            &name,
            &content,
            enabled,
            domain_role,
            domain_placement,
            injection_depth,
            triggers,
        )?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn reorder_prompt_preset_layout(
        &self,
        preset_id: String,
        ordered_entries: Vec<PromptLayoutEntryView>,
    ) -> Result<PromptPresetView, CoreError> {
        let domain_entries = ordered_entries
            .into_iter()
            .map(|e| {
                let kind = match e.entry_kind {
                    LayoutEntryKindView::Anchor => crate::prompt::LayoutEntryKind::Anchor,
                    LayoutEntryKindView::Module => crate::prompt::LayoutEntryKind::Module,
                };
                (kind, e.entry_id)
            })
            .collect::<Vec<_>>();
        self.inner
            .storage
            .reorder_prompt_preset_layout(&preset_id, &domain_entries)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }

    pub fn toggle_layout_entry(
        &self,
        preset_id: String,
        entry_kind: LayoutEntryKindView,
        entry_id: String,
        enabled: bool,
    ) -> Result<PromptPresetView, CoreError> {
        let kind = match entry_kind {
            LayoutEntryKindView::Anchor => crate::prompt::LayoutEntryKind::Anchor,
            LayoutEntryKindView::Module => crate::prompt::LayoutEntryKind::Module,
        };
        self.inner
            .storage
            .toggle_layout_entry(&preset_id, kind, &entry_id, enabled)?;
        self.inner
            .storage
            .get_prompt_preset(&preset_id)?
            .map(Into::into)
            .ok_or_else(|| CoreError::not_found("Prompt preset not found."))
    }
}
