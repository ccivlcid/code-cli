use async_trait::async_trait;
use futures::Stream;
use std::pin::Pin;

use crate::types::{
    ApiMessage, CompletionRequest, ProviderCapabilities, ProviderError, StreamEvent,
};

pub type StreamResult = Pin<Box<dyn Stream<Item = Result<StreamEvent, ProviderError>> + Send>>;

/// LLM 프로바이더 trait
/// 모든 백엔드(Anthropic, OpenAI, Gemini, Cursor, Ollama, CLI 등)가 구현
#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// 프로바이더 이름
    fn name(&self) -> &str;

    /// 스트리밍 완성 요청
    async fn stream_completion(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamResult, ProviderError>;

    /// 모델의 컨텍스트 윈도우 크기
    fn context_window(&self, model: &str) -> u32;

    /// 모델의 최대 출력 토큰 수
    fn max_output_tokens(&self, model: &str) -> u32;

    /// 이 프로바이더가 자체 turn loop와 tool 실행을 관리하는가?
    ///
    /// `true`이면 외부 turn loop는 단 한 번의 응답을 받아서 표시만 하고 종료한다.
    /// CLI 위임형 프로바이더(claude/codex/gemini/agent CLI)는 자기 안에서 이미
    /// multi-turn + tool 실행을 다 끝내고 결과만 stream-json으로 내보내므로,
    /// 우리가 받은 tool_use 블록은 정보용일 뿐 다시 실행해선 안 된다.
    fn is_managed_agent(&self) -> bool {
        false
    }

    /// Static capability surface for the active provider runtime.
    fn capabilities(&self) -> ProviderCapabilities {
        if self.is_managed_agent() {
            ProviderCapabilities::wrap_cli()
        } else {
            ProviderCapabilities::native_api(self.name())
        }
    }

    /// 사용 가능한 모델 ID 목록을 프로바이더에서 동적으로 조회.
    ///
    /// 기본 구현은 빈 Vec을 반환 — UI에서 "동적 목록 미지원, 정적 fallback 사용"으로
    /// 처리한다. CLI 위임형 프로바이더와 같이 자체 인증/모델 라우팅을 갖는
    /// 백엔드는 굳이 override할 필요 없다.
    async fn list_models(&self) -> Result<Vec<String>, ProviderError> {
        Ok(Vec::new())
    }

    /// Token count of the actual flattened prompt this provider will send.
    ///
    /// API providers return `None`: their per-component breakdown
    /// (system + messages + tools) is exact, so callers should use that.
    /// WRAP CLI providers override this to estimate the real stdin/file
    /// payload, including prompt-frame text and any input-budget
    /// truncation, so the UI total and auto-compaction triggers match the
    /// bytes the child process actually receives.
    fn estimate_packed_prompt_tokens(
        &self,
        _messages: &[ApiMessage],
        _system_prompt: &str,
        _model: &str,
    ) -> Option<usize> {
        None
    }
}
