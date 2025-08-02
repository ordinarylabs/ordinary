// generated
declare namespace Ordinary {

interface Claims {
  user: number[],
  role: number,
}

        function setTokenClaims(username: string, claims: Claims): void;

interface WriteUser {
  username: string,
  comments: number[][],
  conversations: number[][],
  messages: number[][],
  display_name: string,
  pronouns: string,
}

    function insertUserModel(user: User): number[]; 
}