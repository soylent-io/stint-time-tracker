<?php
// Seeds the local solidtime instance for Stint's spike and contract tests.
// Run by setup.sh via `php artisan tinker`. Idempotent: reuses existing rows.
use App\Models\{User, Organization, Member, Client, Project, Task};
use App\Enums\{Role, Weekday};
use App\Service\{UserService, OrganizationService, MemberService};

$users = app(UserService::class);
$orgs = app(OrganizationService::class);
$mkUser = fn (string $name, string $email): User => User::where('email', $email)->first()
    ?? $users->createUser($name, $email, bin2hex(random_bytes(16)), 'Europe/Berlin', Weekday::Monday, 'EUR', verifyEmail: true);
$mkOrg = fn (string $name, User $owner): Organization => Organization::where('name', $name)->first()
    ?? $orgs->createOrganization($name, $owner, false, 'EUR');
$owner = $mkUser('Olivia Owner', 'owner@example.test');
$employee = $mkUser('Emil Employee', 'employee@example.test');
$org = $mkOrg('Acme', $owner);
$second = $mkOrg('Side Org', $owner);
if (! Member::where('organization_id', $org->id)->where('user_id', $employee->id)->exists()) {
    app(MemberService::class)->addMember($employee, $org, Role::Employee);
}
$owner->currentOrganization()->associate($org)->save();
$employee->currentOrganization()->associate($org)->save();

$client = Client::firstOrCreate(['organization_id' => $org->id, 'name' => 'Globex']);
$project = function (string $name, ?Client $c, bool $archived = false) use ($org): Project {
    $p = Project::where('organization_id', $org->id)->where('name', $name)->first() ?? new Project();
    $p->name = $name; $p->color = '#ef5350'; $p->is_billable = false; $p->is_public = true;
    $p->organization()->associate($org); $p->client()->associate($c);
    $p->archived_at = $archived ? now() : null; $p->save();
    return $p;
};
$website = $project('Website', $client);
$internal = $project('Internal', null);
$project('Old Project', $client, true);
$task = function (Project $p, string $name, bool $done = false) use ($org): Task {
    $t = Task::where('project_id', $p->id)->where('name', $name)->first() ?? new Task();
    $t->name = $name; $t->project()->associate($p); $t->organization()->associate($org);
    $t->done_at = $done ? now() : null; $t->save();
    return $t;
};
$task($website, 'Design'); $task($website, 'Build'); $task($website, 'Launch', true);
$task($internal, 'Meetings');

// Tokens go to tokens.env (git-ignored), never to stdout.
$lines = [];
foreach (['OWNER' => $owner, 'EMPLOYEE' => $employee] as $role => $u) {
    $lines[] = "SOLIDTIME_{$role}_API_TOKEN=" . $u->createToken('stint-dev')->accessToken;
}
file_put_contents('/tmp/stint-tokens.env', implode("\n", $lines) . "\n");
echo "seeded: org {$org->id}, second org {$second->id}\n";
