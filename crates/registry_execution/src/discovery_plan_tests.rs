use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_registry::DiscoveryPlan;
use cloud_terrastodon_registry::DiscoveryPlanNodeKind;
use cloud_terrastodon_registry::FunctionDescriptor;
use cloud_terrastodon_registry::describe_shape;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

#[derive(Clone, Facet)]
struct Organization;

#[derive(Clone, Facet)]
struct OtherAuth;

#[derive(Clone, Facet)]
#[repr(u8)]
enum AuthChoice {
    Other(OtherAuth),
    Current(
        #[allow(
            dead_code,
            reason = "Planning inspects this payload's shape without constructing a value"
        )]
        AuthenticationSelection,
    ),
}

#[derive(Arbitrary, Clone, Facet)]
struct Project;

#[derive(Clone, Facet)]
struct ProjectArgument;

impl From<Project> for ProjectArgument {
    fn from(_: Project) -> Self {
        panic!("planning must not execute conversions")
    }
}

impl From<ProjectArgument> for Project {
    fn from(_: ProjectArgument) -> Self {
        panic!("planning must not execute reverse conversions")
    }
}

#[derive(Clone, Facet)]
struct ServiceConnection;

#[derive(Clone, Facet)]
struct Unrelated;

#[derive(Facet)]
struct ProjectsRequest {
    org: Organization,
    auth: AuthenticationSelection,
}

#[derive(Facet)]
struct ConnectionsRequest {
    org: Organization,
    auth: AuthenticationSelection,
    project: Cow<'static, ProjectArgument>,
    filter: Option<String>,
}

#[derive(Clone, Facet)]
struct UnrelatedRequest {
    org: Organization,
}

#[derive(Clone, Facet)]
struct MutationRequest {
    org: Organization,
}

#[derive(Clone, Facet)]
struct SolicitingRequest {
    org: Organization,
}

#[derive(Facet)]
struct AmbientProjectRequest {
    filter: Option<String>,
}

macro_rules! nonexecuting_request {
    ($request:ty => $output:ty) => {
        impl ExecutableRequest for $request {
            type Error = eyre::Report;
            type Output = $output;

            fn run<'a>(self, _: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
            where
                Self: 'a,
                Self::Output: 'a,
            {
                panic!("planning must not invoke requests")
            }
        }
    };
}

nonexecuting_request!(ProjectsRequest => Arc<Vec<Arc<Project>>>);
nonexecuting_request!(ConnectionsRequest => Arc<Vec<Arc<ServiceConnection>>>);
nonexecuting_request!(UnrelatedRequest => Unrelated);
nonexecuting_request!(MutationRequest => ServiceConnection);
nonexecuting_request!(SolicitingRequest => ServiceConnection);
nonexecuting_request!(AmbientProjectRequest => Project);
crate::register_executable_request!(ProjectsRequest => Arc<Vec<Arc<Project>>>, effects = [Read]);
crate::register_executable_request!(ConnectionsRequest => Arc<Vec<Arc<ServiceConnection>>>, effects = [Read]);
crate::register_executable_request!(UnrelatedRequest => Unrelated, effects = [Read]);
crate::register_executable_request!(MutationRequest => ServiceConnection, effects = [Write]);
crate::register_executable_request!(SolicitingRequest => ServiceConnection, effects = [Read, Solicit]);
crate::register_executable_request!(AmbientProjectRequest => Project, effects = [Read]);
cloud_terrastodon_registry::register_from!(Project => ProjectArgument, associated = REGISTERED_ARGUMENT);
cloud_terrastodon_registry::register_from!(ProjectArgument => Project, associated = REGISTERED_PROJECT);
cloud_terrastodon_registry::register_thing!(Project);
cloud_terrastodon_registry::register_arbitrary!(Project, associated = REGISTERED_ARBITRARY);

const CATALOG: [&FunctionDescriptor; 8] = [
    ConnectionsRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
    ProjectsRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
    UnrelatedRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
    MutationRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
    SolicitingRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
    Project::REGISTERED_ARGUMENT.descriptor(),
    ProjectArgument::REGISTERED_PROJECT.descriptor(),
    Project::REGISTERED_ARBITRARY.descriptor(),
];

fn plan(
    catalog: impl IntoIterator<Item = &'static FunctionDescriptor>,
    seeds: &[&'static Shape],
    targets: &[&'static Shape],
) -> DiscoveryPlan {
    CancellationToken::new()
        .with_scope(|scope| {
            DiscoveryPlan::build(
                catalog,
                seeds.iter().copied(),
                targets.iter().copied(),
                &scope,
            )
        })
        .expect("planning succeeds without running any operation")
}

#[test]
fn includes_every_required_input_in_a_target_directed_chain() {
    let plan = plan(
        CATALOG,
        &[Organization::SHAPE, AuthenticationSelection::SHAPE],
        &[ServiceConnection::SHAPE],
    );
    assert!(plan.diagnostics.is_empty());
    assert!(plan.nodes.iter().all(|node| node.reachable));
    let requests: Vec<_> = plan
        .nodes
        .iter()
        .filter(|node| node.kind == DiscoveryPlanNodeKind::Request)
        .map(|node| node.label.as_str())
        .collect();
    assert_eq!(requests.len(), 2);
    assert!(requests.contains(&"ProjectsRequest"));
    assert!(requests.contains(&"ConnectionsRequest"));
    for request in ["ProjectsRequest", "ConnectionsRequest"] {
        let node = plan
            .nodes
            .iter()
            .find(|node| node.label == request)
            .unwrap();
        let inputs: Vec<_> = plan
            .edges
            .iter()
            .filter(|edge| edge.target == node.id)
            .map(|edge| edge.label.as_str())
            .collect();
        assert!(inputs.contains(&"org"));
        assert!(inputs.contains(&"auth"));
        if request == "ConnectionsRequest" {
            assert!(inputs.contains(&"project"));
        }
        assert!(!inputs.contains(&"filter"));
        assert!(!inputs.contains(&"cancellation"));
    }
    assert!(plan.edges.iter().all(|edge| {
        edge.source < plan.nodes.len()
            && edge.target < plan.nodes.len()
            && plan.nodes[edge.source].level < plan.nodes[edge.target].level
    }));
}

#[test]
fn missing_auth_blocks_the_chain_and_is_explained() {
    let plan = plan(CATALOG, &[Organization::SHAPE], &[ServiceConnection::SHAPE]);
    assert!(
        !plan
            .nodes
            .iter()
            .find(|node| node.target)
            .unwrap()
            .reachable
    );
    assert!(plan.nodes.iter().any(|node| {
        node.kind == DiscoveryPlanNodeKind::Request
            && node
                .missing_inputs
                .iter()
                .any(|input| input == "auth: AuthenticationSelection")
    }));
    assert_eq!(plan.diagnostics.len(), 1);
}

#[test]
fn writes_solicitation_and_arbitrary_cannot_supply_a_missing_target() {
    let plan = plan(
        [
            MutationRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
            SolicitingRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor(),
            Project::REGISTERED_ARBITRARY.descriptor(),
        ],
        &[Organization::SHAPE],
        &[ServiceConnection::SHAPE, Project::SHAPE],
    );
    assert_eq!(plan.nodes.len(), 2);
    assert!(plan.nodes.iter().all(|node| node.target && !node.reachable));
    assert!(plan.edges.is_empty());
}

#[test]
fn unseeded_conversion_cycle_cannot_invent_values() {
    let catalog = [
        Project::REGISTERED_ARGUMENT.descriptor(),
        ProjectArgument::REGISTERED_PROJECT.descriptor(),
    ];
    let blocked = plan(catalog, &[], &[ProjectArgument::SHAPE]);
    assert!(blocked.nodes.iter().all(|node| !node.reachable));
    let reachable = plan(catalog, &[Project::SHAPE], &[ProjectArgument::SHAPE]);
    assert!(reachable.nodes.iter().all(|node| node.reachable));
    assert_eq!(reachable.nodes.len(), 3);
    assert_eq!(reachable.edges.len(), 2);
}

#[test]
fn a_supplied_catalog_is_the_only_source_of_operations() {
    let plan = plan(
        [ConnectionsRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        &[Organization::SHAPE, AuthenticationSelection::SHAPE],
        &[ServiceConnection::SHAPE],
    );
    assert!(plan.nodes.iter().any(|node| {
        node.missing_inputs
            .iter()
            .any(|input| input == "project: ProjectArgument")
    }));
    assert!(
        !plan
            .nodes
            .iter()
            .find(|node| node.target)
            .unwrap()
            .reachable
    );
}

#[test]
fn seed_enum_variants_do_not_authorize_additional_auth_contexts() {
    let plan = plan(
        CATALOG,
        &[Organization::SHAPE, AuthChoice::SHAPE],
        &[ServiceConnection::SHAPE, OtherAuth::SHAPE],
    );
    assert!(
        plan.nodes
            .iter()
            .filter(|node| node.target)
            .all(|node| !node.reachable)
    );
    assert!(!plan.nodes.iter().any(|node| node.label == "AuthChoice"));
}

#[test]
fn collection_elements_are_planned_without_fabricating_or_executing() {
    let plan = plan(
        [ProjectsRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        &[Organization::SHAPE, AuthenticationSelection::SHAPE],
        &[Project::SHAPE],
    );
    assert!(
        plan.nodes
            .iter()
            .find(|node| node.target)
            .unwrap()
            .reachable
    );
    assert!(
        plan.edges
            .iter()
            .any(|edge| edge.label == "element (if present)")
    );
    // There is no Arbitrary constructor in this catalog and its request executor
    // panics. Empty live results would still have this same structural plan.
}

#[test]
fn explicit_request_seed_is_an_alternative_to_assembling_its_fields() {
    let plan = plan(
        [ProjectsRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        &[ProjectsRequest::SHAPE],
        &[Project::SHAPE],
    );
    assert!(plan.nodes.iter().all(|node| node.reachable));
    assert!(
        !plan
            .nodes
            .iter()
            .any(|node| node.label == describe_shape(AuthenticationSelection::SHAPE))
    );
}

#[test]
fn input_order_and_duplicate_catalog_handles_do_not_change_the_plan() {
    let first = plan(
        CATALOG,
        &[AuthenticationSelection::SHAPE, Organization::SHAPE],
        &[ServiceConnection::SHAPE],
    );
    let second = plan(
        CATALOG.into_iter().rev().chain(CATALOG),
        &[Organization::SHAPE, AuthenticationSelection::SHAPE],
        &[ServiceConnection::SHAPE],
    );
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
}

#[test]
fn requests_without_required_domain_inputs_cannot_bootstrap_ambient_defaults() {
    let catalog = [AmbientProjectRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()];
    let blocked = plan(catalog, &[Organization::SHAPE], &[Project::SHAPE]);
    assert!(blocked.nodes.iter().all(|node| !node.reachable));
    assert!(blocked.nodes.iter().any(|node| {
        node.kind == DiscoveryPlanNodeKind::Request
            && node.missing_inputs == ["input: AmbientProjectRequest"]
    }));
    let explicit = plan(catalog, &[AmbientProjectRequest::SHAPE], &[Project::SHAPE]);
    assert!(explicit.nodes.iter().all(|node| node.reachable));
    assert!(explicit.diagnostics.is_empty());
}
